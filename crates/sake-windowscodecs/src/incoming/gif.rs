//! ゲームの流れの GIF の絵の数、絵の選び方、画素の写し。
//!
//! 流れを読む順は [`sake_windowscodecs_core::incoming::gif::animation`] が決め、ここは流れを呼んで、揃った絵の行を写す。

use std::rc::Rc;

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use sake::win::state;
use sake_image::File;
use sake_windowscodecs_core::grid::lines;
use sake_windowscodecs_core::incoming::Answer;
use sake_windowscodecs_core::incoming::gif::animation::{Animation, Rows, Step};

use super::Waiting;
use super::copy::{Copying, Goal, asked, placed, ticketed};
use crate::Windowscodecs;
use crate::cases::WindowscodecsCase;
use crate::frame;
use crate::decoder::decoding;
use crate::flow::Tap;
use crate::objects::{Face, Halt, given, retain, shown, write};
use sake_windowscodecs_core::refusal::Refusal;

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

/// GIF のデコーダー `this` の流れ。
///
/// # 契約
/// - 拒む: ゲームの流れのデコーダーでなければ `End`
/// - 後: 流れの番号 @test(sake::guests wicstreamgif::the_default_host_matches_windows)
fn stream_of(ctx: &Ctx<'_, '_, Windowscodecs>, this: u32) -> Result<u32, Halt> {
    let Tap::Guest(stream) = decoding(ctx, API, this)?.tap else { return Err(state("GIF の流れ").into()) };
    Ok(stream)
}

/// IWICBitmapDecoder::GetFrameCount。
///
/// # 契約
/// - 拒む: 呼び順を測っていない形は `UnmeasuredFile`
/// - 後: 出力先の NULL は E_INVALIDARG。ほかは絵の数を書いて S_OK か、流れの呼び出し @test(sake::guests wicstreamgif::the_default_host_matches_windows)
pub(crate) fn counted(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, out: Va) -> Result<Reply, End> {
    looked(ctx, this, Goal::Count, out)
}

/// IWICBitmapDecoder::GetFrame。
///
/// # 契約
/// - 拒む: 呼び順を測っていない形は `UnmeasuredFile`
/// - 後: 出力先の NULL は E_INVALIDARG、無い番目は FRAMEMISSING。ほかは絵のポインタを書いて S_OK か、流れの呼び出し @test(sake::guests wicstreamgif::the_default_host_matches_windows)
pub(crate) fn chosen(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, number: u32, out: Va) -> Result<Reply, End> {
    looked(ctx, this, Goal::Frame(number), out)
}

/// `goal` を調べ始める。
///
/// # 契約
/// - 後: 答えか、流れの呼び出し @test(sake::guests wicstreamgif::the_default_host_matches_windows)
fn looked(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, goal: Goal, out: Va) -> Result<Reply, End> {
    let started = (|| {
        given(out)?;
        let stream = stream_of(ctx, this)?;
        let animation = animation_of(ctx, this)?;
        let step = match goal {
            Goal::Count => animation.count(),
            Goal::Frame(number) => animation.seek(number),
        };
        let copying = Copying { this, stream, x: 0, y: 0, width: 0, height: 0, stride: 0, out, waiting: Waiting::Plain, lines: None, pull: None, goal: Some(goal) };
        let ticket = ticketed(ctx)?;
        pursued(ctx, ticket, copying, step)
    })();
    match started {
        Ok(reply) | Err(Halt::Answer(reply)) => Ok(reply),
        Err(Halt::End(end)) => Err(end),
    }
}

/// 調べている間の、流れの方法の答え `answer` の後。
///
/// # 契約
/// - 拒む: 呼び順を測っていない答えは `UnmeasuredFile`
/// - 後: 次の呼び出しか、結果 @test(sake::guests wicstreamgif::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 流れを呼んだ後で断る
pub(super) fn sought(ctx: &mut Ctx<'_, '_, Windowscodecs>, ticket: u32, copying: Copying, answer: &Answer) -> Result<Reply, Halt> {
    let step = animation_of(ctx, copying.this)?.answered(answer);
    pursued(ctx, ticket, copying, step)
}

/// 調べ終えた答えを書く。知った絵はデコーダーのファイルへ足す。
///
/// # 契約
/// - 拒む: 書けない出力先は access violation
/// - 後: 絵の数か絵のポインタを書いて S_OK @test(sake::guests wicstreamgif::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 絵の区画を作った後で書けずに止まる
fn found(ctx: &mut Ctx<'_, '_, Windowscodecs>, copying: &Copying, goal: Goal) -> Result<Reply, Halt> {
    let animation = animation_of(ctx, copying.this)?;
    let frames = animation.frames();
    let outline = animation.outline();
    let decoding = frame::settle(ctx, API, copying.this)?;
    if decoding.file.pictures.len() != usize::try_from(frames).map_err(|_| state("絵の数"))? {
        let mut file = File::read(&outline).map_err(|_| unsupported(API, WindowscodecsCase::UnmeasuredFile))?;
        // 絵の区切りは読み手が流れから調べるので、ファイルの中を読み進めない。
        file.scan = None;
        decoding.file = Rc::new(file);
        decoding.data = Rc::from(outline);
    }
    match goal {
        Goal::Count => write(ctx, copying.out, &frames.to_le_bytes())?,
        Goal::Frame(number) => {
            let addr = shown(ctx, copying.this, Face::Frame(number))?;
            write(ctx, copying.out, &addr.to_le_bytes())?;
            retain(ctx, API, addr)?;
        }
    }
    Ok(Reply::Return(S_OK))
}

/// 写しを始める。
///
/// # 契約
/// - 拒む: 呼び順を測っていない写しは `UnmeasuredFile`
/// - 後: 流れの呼び出しか、画素を書いた答え @test(sake::guests wicstreamgif::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 流れを呼んだ後で断る
pub(super) fn started(ctx: &mut Ctx<'_, '_, Windowscodecs>, ticket: u32, copying: Copying) -> Result<Reply, Halt> {
    let height = frame::shot(ctx, API, copying.this)?.size.height;
    let number = frame::framed(ctx, API, copying.this)?.1;
    let below = lines(copying.rect());
    let decoder = copying.this;
    let step = animation_of(ctx, decoder)?.copy(number, Rows { top: below.start, bottom: below.end }, height);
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
/// - 拒む: 呼び順を測っていない形と、読めない画素は `UnmeasuredFile`。無い絵は FRAMEMISSING
/// - 後: 流れの呼び出しか、行を置き場へ書いた答えか、尋ねた答え @test(sake::guests wicstreamgif::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 流れを呼んだ後で断る
fn pursued(ctx: &mut Ctx<'_, '_, Windowscodecs>, ticket: u32, copying: Copying, step: Step) -> Result<Reply, Halt> {
    match (step, copying.goal) {
        (Step::Ask(ask), _) => asked(ctx, ticket, copying, ask),
        (Step::Known, Some(goal)) => found(ctx, &copying, goal),
        (Step::Missing, Some(_)) => Err(Refusal::FrameMissing.into()),
        (Step::Ready(made), None) => {
            let file = File::read(&made).map_err(|_| unsupported(API, WindowscodecsCase::UnmeasuredFile))?;
            let picture = file.pictures.first().ok_or(state("GIF の絵"))?;
            placed(ctx, &copying, picture, copying.rect())?;
            Ok(Reply::Return(S_OK))
        }
        (Step::Known | Step::Missing, None) | (Step::Ready(_), Some(_)) => Err(state("GIF の読み手の答え").into()),
        (Step::Unmeasured, _) => Err(unsupported(API, WindowscodecsCase::UnmeasuredFile).into()),
    }
}
