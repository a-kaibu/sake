//! ゲストの作った源の色からパレットを選ぶ殻: core の [`sake_windowscodecs_core::sampling`] の頼みを運ぶ。

use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake::win::step::concluded;
use sake_image::Size;
use sake_winapi::invoke::Returned;
use sake_winapi::step::Step;
pub use sake_windowscodecs_core::sampling::{Next, Start};
use sake_windowscodecs_core::sampling::{self, Supplied, Wanted};

use super::convert;
use super::create::dropped;
use super::calls::invoked;
use crate::Windowscodecs;
use crate::loads::{self, inked};
use crate::objects::{Halt, counting, made};

/// 呼んでいる方法の名前。
const API: &str = "IWICPalette::InitializeFromBitmap";

/// 源に聞き始める。`converting` は、形式の変換器の初期化のための読みなら、読み終えた後で続けるもの。
///
/// # 契約
/// - 前: 引数とパレットは確かめた後 @caller
/// - 拒む: core の [`sampling::start`] の拒むもの
/// - 後: 始めの源の呼び出し @test(sake::guests wicguestpal::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
pub(crate) fn start(ctx: &mut Ctx<'_, '_, Windowscodecs>, begin: Start, converting: Option<convert::Resume>) -> Result<Reply, Halt> {
    let step = sampling::start(counting(ctx), begin);
    drive(ctx, converting, step)
}

/// 大きさ `size` の CMYK の源を、形式・大きさ・インターフェイスを聞き終えた所から読む。
///
/// # 契約
/// - 拒む: [`start`] の拒むもの
/// - 後: GetResolution の呼び出し @test(sake::guests wicguestcut::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
pub(super) fn inked_from(ctx: &mut Ctx<'_, '_, Windowscodecs>, begin: Start, size: Size, converting: convert::Resume) -> Result<Reply, Halt> {
    let step = sampling::inked(counting(ctx), begin, size);
    drive(ctx, Some(converting), step)
}

/// 源を呼んで戻った続き。
///
/// # 契約
/// - 前: `contents` は渡した場所の今の中身 @caller
/// - 拒む: core の [`sampling::resume`] の拒むもの
/// - 後: 次の呼び出しか、始めた方法の答え @test(sake::guests wicguestpal::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 写す途中で止まる
pub(super) fn returned(ctx: &mut Ctx<'_, '_, Windowscodecs>, next: Next, converting: Option<convert::Resume>, result: u32, contents: &[Vec<u8>]) -> Result<Reply, Halt> {
    let supplied = Supplied::Returned(Returned { value: result, blocks: contents.to_vec() });
    let step = sampling::resume(counting(ctx), next, supplied);
    drive(ctx, converting, step)
}

/// 頼みがゲストの呼び出しになるか、読みが終わるまで進める。変換器のための読みは、答えを変換器の初期化へ渡す。
///
/// # 契約
/// - 拒む: 頼みの拒むもの
/// - 後: ゲストの呼び出しか、始めた方法の答え @test(sake::guests wicguestcut::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 写す途中で止まる
fn drive(ctx: &mut Ctx<'_, '_, Windowscodecs>, converting: Option<convert::Resume>, mut step: Result<Step<Wanted, Next>, sake_winapi::step::Halt>) -> Result<Reply, Halt> {
    loop {
        let (wanted, next) = match step {
            Ok(Step::Ask(wanted, next)) => (wanted, next),
            Ok(Step::Done(answer)) => match converting {
                Some(resume) => return convert::colors_read(ctx, resume, answer.value),
                None => return Ok(concluded(ctx, API, Ok(answer))?),
            },
            Err(halt) => return Ok(concluded(ctx, API, Err(halt))?),
        };
        let supplied = match wanted {
            Wanted::Call(invoke) => return Ok(invoked(ctx, invoke, super::Step::Sample(next, converting))),
            Wanted::Object(object) => Supplied::Made(made(ctx, *object)?),
            Wanted::Block(bytes) => Supplied::Block(ctx.heap_alloc_zeroed(bytes)?),
            Wanted::Finish { palette, block, inked: cmyk, loaded } => {
                finish(ctx, palette, block, (cmyk, loaded))?;
                Supplied::Done
            }
        };
        step = sampling::resume(counting(ctx), next, supplied);
    }
}

/// 読みの後始末。
///
/// # 契約
/// - 拒む: 最後のエラーを書けないか、ブロックを返せなければ `End`
/// - 後: 0 は何もしない @test(sake::guests wicguestpal::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中で止まる
fn finish(ctx: &mut Ctx<'_, '_, Windowscodecs>, palette: u32, block: u32, (cmyk, loaded): (bool, bool)) -> Result<(), Halt> {
    if cmyk {
        inked(ctx)?;
    }
    if loaded {
        loads::bitmap(ctx)?;
    }
    dropped(ctx, palette)?;
    if block != 0 {
        ctx.heap_return(block, "パレットの源の置き場")?;
    }
    Ok(())
}
