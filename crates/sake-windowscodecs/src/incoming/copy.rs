//! ゲームの流れの絵の画素の写しと、GIF の絵の数と絵の選び方。
//!
//! 写し方は core の [`sake_windowscodecs_core::incoming::copying`] が決め、ここは流れを呼び、置き場を扱い、絵のポインタを作る。

use sake_winapi::portable::WordOut;
use core::ops::ControlFlow;

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_winapi::invoke::Returned;
use sake_winapi::step::Step as Outcome;
use sake_windowscodecs_core::incoming::copying::{self, Goal, Look, Supplied, Wanted};
use sake_windowscodecs_core::source::pixels::Call;

use super::taken;
use crate::Windowscodecs;
use crate::foreign::{called, pending};
use crate::objects::{Face, Halt, retain, shown, write};

/// 呼ばれた関数。
const API: &str = "IWICBitmapSource::CopyPixels";

/// ゲームの流れの絵か、その上の変換なら、CopyPixels を始める。
///
/// # 契約
/// - 拒む: core の [`copying::start`] の拒むもの
/// - 後: 流れの呼び出しか、呼び出しの答え。他の物なら `None` @test(sake::guests wicpixels::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 流れを呼んだ後で断る
pub(crate) fn started(ctx: &mut Ctx<'_, '_, Windowscodecs>, call: Call) -> Result<Option<Reply>, Halt> {
    match copying::start(lending(ctx), call).transpose() {
        Some(step) => drive(ctx, step).map(Some),
        None => Ok(None),
    }
}

/// IWICBitmapDecoder::GetFrameCount。
///
/// # 契約
/// - 拒む: 呼び順を測っていない形は `UnmeasuredFile`
/// - 後: core の [`copying::look`] @test(sake::guests wicstreamgif::the_default_host_matches_windows)
pub(crate) fn counted(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, out: Va) -> Result<Reply, End> {
    looked(ctx, Look { this, goal: Goal::Count, out: WordOut::narrow(out) })
}

/// IWICBitmapDecoder::GetFrame。
///
/// # 契約
/// - 拒む: 呼び順を測っていない形は `UnmeasuredFile`
/// - 後: core の [`copying::look`] @test(sake::guests wicstreamgif::the_default_host_matches_windows)
pub(crate) fn chosen(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, number: u32, out: WordOut) -> Result<Reply, End> {
    looked(ctx, Look { this, goal: Goal::Frame(number), out })
}

/// `look` を調べ始める。
///
/// # 契約
/// - 後: 答えか、流れの呼び出し @test(sake::guests wicstreamgif::the_default_host_matches_windows)
fn looked(ctx: &mut Ctx<'_, '_, Windowscodecs>, look: Look) -> Result<Reply, End> {
    let step = copying::look(lending(ctx), look);
    match drive(ctx, step) {
        Ok(reply) | Err(Halt::Answer(reply)) => Ok(reply),
        Err(Halt::End(end)) => Err(end),
    }
}

/// 流れの方法が `result` を返した後。
///
/// # 契約
/// - 拒む: core の [`copying::resume`] の拒むもの
/// - 後: 次の呼び出しか、呼び出しの答え @test(sake::guests wicpixels::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 流れを呼んだ後で断る
pub(crate) fn returned(ctx: &mut Ctx<'_, '_, Windowscodecs>, next: copying::Next, result: u32, contents: &[Vec<u8>]) -> Result<Reply, Halt> {
    let supplied = Supplied::Returned(Returned { value: result, blocks: contents.to_vec() });
    let step = copying::resume(lending(ctx), next, supplied);
    drive(ctx, step)
}

/// 写しに貸すもの。
///
/// # 契約
/// - 後: WIC の物とゲストのメモリ @test(sake::guests wicpixels::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 借りる
fn lending<'a>(ctx: &'a mut Ctx<'_, '_, Windowscodecs>) -> copying::State<'a> {
    let (dll, guest, word) = crate::reached(ctx);
    copying::State { objects: &mut dll.objects, guest, word }
}

/// 頼みがゲストの呼び出しになるか、呼び出しが答えるまで進める。
///
/// # 契約
/// - 拒む: 頼みの拒むもの
/// - 後: ゲストの呼び出しか、呼び出しの答え @test(sake::guests wicpixels::the_default_host_matches_windows) @test(sake::guests wicstreamgif::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 流れを呼んだ後で断る
fn drive(ctx: &mut Ctx<'_, '_, Windowscodecs>, mut step: Result<Outcome<Wanted, copying::Next>, sake_winapi::step::Halt>) -> Result<Reply, Halt> {
    loop {
        let (wanted, next) = match pending(ctx, API, step)? {
            ControlFlow::Continue(asked) => asked,
            ControlFlow::Break(reply) => return Ok(reply),
        };
        let supplied = match wanted {
            Wanted::Call(invoke) => return Ok(called(ctx, invoke, &crate::Next::Copying(next))),
            Wanted::Alloc(len) => Supplied::Block(ctx.heap_alloc_zeroed(len)?),
            Wanted::Take { block, count } => Supplied::Taken(taken(ctx, block, count)?),
            Wanted::Room => {
                if ctx.dll_mut().rooms.take() {
                    ctx.set_last_error(WinError::SUCCESS)?;
                }
                Supplied::Done
            }
            Wanted::Show { decoder, number, out } => {
                let addr = shown(ctx, decoder, Face::Frame(number))?;
                write(ctx, out.at(), &out.width().address(addr))?;
                retain(ctx, API, addr)?;
                Supplied::Done
            }
        };
        step = copying::resume(lending(ctx), next, supplied);
    }
}
