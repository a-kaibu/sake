//! ゲームの流れの GIF の最初の絵の画素の写し。
//!
//! 流れを読む順は [`sake_windowscodecs_core::incoming::gif::animation`] が決め、ここは流れを呼んで、揃った絵の行を写す。

use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use sake::win::state;
use sake_image::File;
use sake_windowscodecs_core::grid::lines;
use sake_windowscodecs_core::incoming::Answer;
use sake_windowscodecs_core::incoming::gif::animation::{Animation, Copy, Rows};

use super::copy::{Copying, asked, placed};
use crate::Windowscodecs;
use crate::cases::WindowscodecsCase;
use crate::frame;
use crate::objects::Halt;

/// 呼ばれた関数。
const API: &str = "IWICBitmapSource::CopyPixels";

/// `this` の絵のデコーダーの、GIF の読み具合。
///
/// # 契約
/// - 拒む: デコーダーが無くなっていれば `End`
/// - 後: 読み具合を貸す @test(sake::guests wicstreamgif::the_default_host_matches_windows)
fn animation_of<'c>(ctx: &'c mut Ctx<'_, '_, Windowscodecs>, this: u32) -> Result<&'c mut Animation, Halt> {
    Ok(frame::settle(ctx, API, this)?.animation.as_mut().ok_or(state("GIF の読み具合"))?)
}

/// 写しを始める。
///
/// # 契約
/// - 拒む: 呼び順を測っていない写しは `UnmeasuredFile`
/// - 後: 流れの呼び出しか、画素を書いた答え @test(sake::guests wicstreamgif::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 流れを呼んだ後で断る
pub(super) fn started(ctx: &mut Ctx<'_, '_, Windowscodecs>, ticket: u32, copying: Copying) -> Result<Reply, Halt> {
    let height = frame::shot(ctx, API, copying.this)?.size.height;
    let below = lines(copying.rect());
    let step = animation_of(ctx, copying.this)?.copy(Rows { top: below.start, bottom: below.end }, height);
    pursued(ctx, ticket, copying, step)
}

/// 流れの方法の答え `answer` の後。
///
/// # 契約
/// - 拒む: 呼び順を測っていない答えは `UnmeasuredFile`
/// - 後: 流れの呼び出しか、画素を書いた答え @test(sake::guests wicstreamgif::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 流れを呼んだ後で断る
pub(super) fn returned(ctx: &mut Ctx<'_, '_, Windowscodecs>, ticket: u32, copying: Copying, answer: &Answer) -> Result<Reply, Halt> {
    let step = animation_of(ctx, copying.this)?.answered(answer);
    pursued(ctx, ticket, copying, step)
}

/// 次にすること `step` をする。
///
/// # 契約
/// - 拒む: 呼び順を測っていない形と、読めない画素は `UnmeasuredFile`
/// - 後: 流れの呼び出しか、行を置き場へ書いた答え @test(sake::guests wicstreamgif::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 流れを呼んだ後で断る
fn pursued(ctx: &mut Ctx<'_, '_, Windowscodecs>, ticket: u32, copying: Copying, step: Copy) -> Result<Reply, Halt> {
    let made = match step {
        Copy::Ask(ask) => return asked(ctx, ticket, copying, ask),
        Copy::Ready(made) => made,
        Copy::Unmeasured => return Err(unsupported(API, WindowscodecsCase::UnmeasuredFile).into()),
    };
    let file = File::read(&made).map_err(|_| unsupported(API, WindowscodecsCase::UnmeasuredFile))?;
    let picture = file.pictures.first().ok_or(state("GIF の絵"))?;
    placed(ctx, &copying, picture, copying.rect())?;
    Ok(Reply::Return(S_OK))
}
