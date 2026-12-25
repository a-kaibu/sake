//! [`sake_gl::surface`] の型に DC の番号を当てたものと、その答えを Windows の値にする所。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::Hwnd;
use sake::win::ctx::{Ctx, SetsLastError};
use sake::win::error::WinError;
use sake_gdi32::Hgdi;
use sake_gl::surface::{self, Refused, Unmeasured};

use crate::cases::Opengl32Case;

/// 描く先。
pub(crate) type Target = surface::Target<Hwnd, Hgdi>;
/// 渡された DC が何か。
pub(crate) type Aim = surface::Aim<Hwnd, Hgdi>;
/// 描く先の今の様子。
pub(crate) type Seen = surface::Seen<Hwnd, Hgdi>;
pub(crate) use sake_gl::surface::Answer;

/// 失敗の理由にする最後のエラー。
///
/// # 契約
/// - 後: Windows の番号 @test(sake::guests wglctx::the_default_host_matches_windows) @test(sake::guests pixopen::the_default_host_matches_windows)
pub(crate) const fn win_error(refused: Refused) -> WinError {
    match refused {
        Refused::InvalidHandle => WinError::INVALID_HANDLE,
        Refused::NotSupported => WinError::NOT_SUPPORTED,
        Refused::InvalidParameter => WinError::INVALID_PARAMETER,
        Refused::InvalidPixelFormat => WinError::code::<2000>(),
        Refused::InvalidFlags => WinError::INVALID_FLAGS,
        Refused::InvalidFunction => WinError::INVALID_FUNCTION,
        Refused::Busy => WinError::code::<170>(),
        Refused::EndedDc => WinError::code::<2004>(),
    }
}

/// 測っていない使い方の `api` の呼び出しを止める。
///
/// # 契約
/// - 後: 使い方ごとの [`Opengl32Case`] @test(sake::guests wglctx::the_default_host_matches_windows)
pub(crate) fn halted(api: &'static str) -> impl FnOnce(Unmeasured) -> End {
    move |what| {
        let case = match what {
            Unmeasured::EndedDc => Opengl32Case::EndedDc,
            Unmeasured::CopyFromOtherThread => Opengl32Case::CopyFromOtherThread,
            Unmeasured::ShareWithItself => Opengl32Case::ShareWithItself,
        };
        unsupported(api, case)
    }
}

/// 答えを呼び出したスレッドに返す。
pub(crate) trait Respond {
    /// 答えを呼び出したスレッドの最後のエラーと関数の値にする。
    ///
    /// # 契約
    /// - 拒む: 最後のエラーを書けなければ `End`
    /// - 後: エラーがあれば最後のエラーにし、値を返す @test(sake::guests pixopen::the_default_host_matches_windows)
    /// - 変える: ctx
    /// - 失敗: 変えうる ctx — 書く途中で止まる
    fn reply<D: SetsLastError>(self, ctx: &mut Ctx<'_, '_, D>) -> Result<Reply, End>;
}

impl Respond for Answer {
    fn reply<D: SetsLastError>(self, ctx: &mut Ctx<'_, '_, D>) -> Result<Reply, End> {
        match self.error {
            Some(refused) => ctx.fail(win_error(refused), self.value),
            None => Ok(Reply::Return(self.value)),
        }
    }
}
