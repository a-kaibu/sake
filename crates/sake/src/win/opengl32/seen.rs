//! 描く先の今の様子 (選んだ形式と面の有り無し) と、それだけで決まる答え。
//!
//! 全て Windows 実機 (guest/pixopen.golden・guest/pixfmt.golden・guest/wglctx.golden) で測った。

use sake_gl::format::{Buffers, Number};

use crate::end::End;
use crate::win::api::unsupported;
use crate::win::cases::Opengl32Case;
use crate::win::error::WinError;

use super::INVALID_PIXEL_FORMAT;
use super::formats::{Answer, Target};

#[cfg(kani)]
pub(super) mod proofs;

/// ウィンドウに描けない形式を選んだときのエラー。
const WINDOW_REFUSED: WinError = WinError::INVALID_FLAGS;
/// 入れ替える面のビットのうち、主の面。
pub(in crate::win) const MAIN_PLANE: u32 = 1;

/// 描く先の今の様子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Seen {
    /// 生きている描く先。
    Live {
        /// 描く先。
        target: Target,
        /// 色のビット数。
        depth: u32,
        /// 選んだ形式。
        chosen: Option<Number>,
        /// 文脈を今のものにしたことがあるか (面を作ってあるか)。
        linked: bool,
    },
    /// 消した DC。
    Ended,
    /// DC でない。
    NotDc,
}

impl Seen {
    /// 描く先の形式を選ぶ答えと、新しく残す形式。`error` は、番号を調べる前の最後のエラー。
    ///
    /// # 契約
    /// - 拒む: 消した DC は測っていないので `End`
    /// - 後: 選べたら 1。同じ形式をもう一度選んでも 1。DC でなければ ERROR_INVALID_HANDLE、番号の外は ERROR_INVALID_PARAMETER、違う形式を選んだ後は ERROR_INVALID_PIXEL_FORMAT、ウィンドウに描けない形式は ERROR_INVALID_FLAGS、色のビット数の違うビットマップは ERROR_INVALID_FUNCTION で 0。ビットマップに描けない形式は `error` のまま 0 @kani(gl_format_kept) @test(sake::guests pixopen::the_default_host_matches_windows) @test(sake::guests pixfmt::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ゲストの渡すどの番号でも (範囲の外は 0 で答える)
    #[flux_rs::spec(fn(Self, &str, u32, Option<WinError>) -> Result<(Answer, Option<(Target, Number)>), End>)]
    pub(super) fn settle(self, api: &'static str, index: u32, error: Option<WinError>) -> Result<(Answer, Option<(Target, Number)>), End> {
        let (target, depth, chosen) = match self {
            Seen::NotDc => return Ok((Answer::fail(WinError::INVALID_HANDLE), None)),
            Seen::Ended => return Err(unsupported(api, Opengl32Case::EndedDc)),
            Seen::Live { target, depth, chosen, .. } => (target, depth, chosen),
        };
        let Some(number) = Number::new(index) else { return Ok((Answer::fail(WinError::INVALID_PARAMETER), None)) };
        if let Some(chosen) = chosen {
            return Ok((if chosen == number { Answer { value: 1, error } } else { Answer::fail(INVALID_PIXEL_FORMAT) }, None));
        }
        let format = number.format();
        Ok(match target {
            Target::Window(_) | Target::Screen if !format.draws_to_window() => (Answer::fail(WINDOW_REFUSED), None),
            Target::Memory(_) if !format.draws_to_bitmap() => (Answer { value: 0, error }, None),
            Target::Memory(_) if u32::from(format.color.bits()) != depth => (Answer::fail(WinError::INVALID_FUNCTION), None),
            Target::Window(_) | Target::Screen | Target::Memory(_) => (Answer { value: 1, error }, Some((target, number))),
        })
    }

    /// 表と裏の面を入れ替える (SwapBuffers)。裏の面があるのは、二枚の面の形式で文脈を今のものにしたことのあるウィンドウ。
    ///
    /// # 契約
    /// - 拒む: 消した DC は測っていないので `None`
    /// - 後: メモリ DC は 1、裏の面のあるウィンドウは入れ替えて 1、無いウィンドウは 0。形式を選んでいないウィンドウと DC でないハンドルは 0 と ERROR_INVALID_HANDLE @kani(gl_format_swaps) @test(sake::guests pixopen::the_default_host_matches_windows) @test(sake::guests wglctx::the_default_host_matches_windows)
    pub(in crate::win) const fn swap(self) -> Option<Answer> {
        match self {
            Seen::Live { target: Target::Memory(_), .. } => Some(Answer::quiet(1)),
            Seen::Live { chosen: Some(number), linked, .. } => Some(Answer::quiet(if linked && matches!(number.format().buffers, Buffers::Double) { 1 } else { 0 })),
            Seen::Live { chosen: None, .. } | Seen::NotDc => Some(Answer::fail(WinError::INVALID_HANDLE)),
            Seen::Ended => None,
        }
    }

    /// 主の面を入れ替えると、裏の面を写すことになる描く先。
    ///
    /// # 契約
    /// - 拒む: 主の面を求めないか、裏の面のあるウィンドウか画面でなければ `None`
    /// - 後: 描く先。このとき [`Seen::swap`] も [`Seen::swap_layers`] も 1 @kani(gl_format_swaps) @test(sake::guests glshare::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ゲストの渡すどのビットでも (主の面だけを見る)
    #[flux_rs::spec(fn(Self, u32) -> Option<Target>)]
    pub(super) const fn turned(self, planes: u32) -> Option<Target> {
        match self {
            Seen::Live { target: target @ (Target::Window(_) | Target::Screen), chosen: Some(number), linked: true, .. } if planes & MAIN_PLANE != 0 && matches!(number.format().buffers, Buffers::Double) => Some(target),
            Seen::Live { .. } | Seen::Ended | Seen::NotDc => None,
        }
    }

    /// 重ねの面 `planes` の入れ替え (wglSwapLayerBuffers)。重ねの面は無いので、主の面を求めなければ何もしない。
    ///
    /// # 契約
    /// - 拒む: 消した DC は測っていないので `None`
    /// - 後: 主の面 (1 のビット) を求めなければ 1、求めれば [`Seen::swap`] の値。形式を選んでいなければ (メモリ DC も DC でないハンドルも) 最後のエラーを変えずに 0 @kani(gl_format_swaps) @test(sake::guests wglctx::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ゲストの渡すどのビットでも (主の面だけを見る)
    #[flux_rs::spec(fn(Self, u32) -> Option<Answer>)]
    pub(super) const fn swap_layers(self, planes: u32) -> Option<Answer> {
        match self {
            Seen::Live { chosen: Some(_), .. } if planes & MAIN_PLANE == 0 => Some(Answer::quiet(1)),
            Seen::Live { chosen: Some(_), .. } | Seen::Ended => self.swap(),
            Seen::Live { chosen: None, .. } | Seen::NotDc => Some(Answer::quiet(0)),
        }
    }

    /// wglSwapMultipleBuffers の一つの DC の入れ替え。
    ///
    /// # 契約
    /// - 拒む: 消した DC は測っていないので `None`
    /// - 後: メモリ DC は 1、形式を選んだウィンドウは [`Seen::swap_layers`] の値、選んでいなければ 0。DC でないハンドルは 0 と ERROR_INVALID_HANDLE @kani(gl_format_swaps) @test(sake::guests wglctx::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ゲストの渡すどのビットでも (主の面だけを見る)
    #[flux_rs::spec(fn(Self, u32) -> Option<Answer>)]
    pub(super) const fn swap_one(self, planes: u32) -> Option<Answer> {
        match self {
            Seen::Live { target: Target::Memory(_), .. } | Seen::NotDc => self.swap(),
            Seen::Live { .. } | Seen::Ended => self.swap_layers(planes),
        }
    }

    /// 重ねの面 `plane` の説明 (wglDescribeLayerPlane) の答え。
    ///
    /// # 契約
    /// - 後: いつも 0。DC でなければ ERROR_INVALID_HANDLE、形式の番号の外と主の面でない番号は ERROR_INVALID_PARAMETER、主の面なら最後のエラーは変えない @kani(gl_layer_planes) @test(sake::guests wglctx::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ゲストの渡すどの番号でも
    #[flux_rs::spec(fn(Self, u32, i32) -> Answer)]
    pub(super) const fn described(self, index: u32, plane: i32) -> Answer {
        match self {
            Seen::NotDc => Answer::fail(WinError::INVALID_HANDLE),
            Seen::Live { .. } | Seen::Ended if Number::new(index).is_some() && plane == 0 => Answer::quiet(0),
            Seen::Live { .. } | Seen::Ended => Answer::fail(WinError::INVALID_PARAMETER),
        }
    }

    /// 作る文脈の描く先と形式。作れなければ最後のエラー。
    ///
    /// # 契約
    /// - 拒む: 消した DC は測っていないので `None`
    /// - 後: 選んだ形式の文脈を作る。DC でなければ ERROR_INVALID_HANDLE、形式を選んでいなければ ERROR_INVALID_PIXEL_FORMAT @kani(gl_context_starts) @test(sake::guests wglctx::the_default_host_matches_windows)
    pub(super) const fn start(self) -> Option<Result<(Target, Number), WinError>> {
        match self {
            Seen::Live { target, chosen: Some(number), .. } => Some(Ok((target, number))),
            Seen::Live { chosen: None, .. } => Some(Err(INVALID_PIXEL_FORMAT)),
            Seen::NotDc => Some(Err(WinError::INVALID_HANDLE)),
            Seen::Ended => None,
        }
    }

    /// 重ねの面 `plane` の文脈を作る (wglCreateLayerContext) 答え。
    ///
    /// # 契約
    /// - 拒む: 主の面か、形式を選んでいない描く先なら `None` (wglCreateContext と同じ)
    /// - 後: いつも 0 で、上の面だけが ERROR_INVALID_PARAMETER を残す @kani(gl_layer_planes) @test(sake::guests wglctx::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ゲストの渡すどの番号でも
    #[flux_rs::spec(fn(Self, i32) -> Option<Answer>)]
    pub(super) const fn layer(self, plane: i32) -> Option<Answer> {
        match self {
            Seen::Live { chosen: Some(_), .. } if plane < 0 => Some(Answer::quiet(0)),
            Seen::Live { chosen: Some(_), .. } if plane > 0 => Some(Answer::fail(WinError::INVALID_PARAMETER)),
            Seen::Live { .. } | Seen::Ended | Seen::NotDc => None,
        }
    }

    /// 重ねの面 `plane` の色表の関数の答え。
    ///
    /// # 契約
    /// - 後: いつも 0。形式を選んだ DC の主の面でない番号だけが、最後のエラーを ERROR_INVALID_PARAMETER にする @kani(gl_layer_planes) @test(sake::guests wglctx::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ゲストの渡すどの番号でも
    #[flux_rs::spec(fn(Self, i32) -> Answer)]
    pub(super) const fn palette(self, plane: i32) -> Answer {
        match self {
            Seen::Live { chosen: Some(_), .. } if plane != 0 => Answer::fail(WinError::INVALID_PARAMETER),
            Seen::Live { .. } | Seen::Ended | Seen::NotDc => Answer::quiet(0),
        }
    }
}
