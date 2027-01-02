//! 帯を描く順: 親に地を塗らせ (WM_ERASEBKGND)、親へ NM_CUSTOMDRAW を送り、ボタンを描く (Windows 実機
//! guest/toolbarshow.golden・toolbarshow6.golden)。
//!
//! - 平らな帯の地は親が塗る。親の DC の原点は、帯のクライアントが親の中にある所へずらす。
//! - 版 5.82 は WM_ERASEBKGND で、版 6 は描くときに親へ塗らせる。版 6 の平らな帯は、画面にもアプリの DC にも、バッファに
//!   描いてから写す。

use sake_geom::Size;
use sake_ordered::BTreeMap;
use sake_winapi::args::Hwnd;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use super::{Aim, Bar, Bars, Function, Job, Next, Procedure, Request, Seen, Told, ask, done, held, lacking, message, mismatched, refused};
use super::super::flat;
use super::super::notify::{self, Notice};
use super::super::paint::Ground;
use crate::cases::Comctl32Case;

const WM_ERASEBKGND: u32 = 0x0014;
const WM_NOTIFY: u32 = 0x004E;
/// 作業のブロックの大きさ (NMTBCUSTOMDRAW。始めは点と四角とポインタの置き場にも使う)。
const BLOCK: u32 = 112;
/// PAINTSTRUCT の大きさ。
pub(super) const PAINTSTRUCT: u32 = 64;

fn heap() -> Halt {
    refused(Comctl32Case::OutOfHeap)
}

fn screen() -> Halt {
    refused(Comctl32Case::ScreenDc)
}

fn write(guest: &mut Guest<'_>, at: u32, bytes: &[u8]) -> Result<(), Halt> {
    guest.write(Va::new(at), bytes).map_err(|_| heap())
}

/// クライアントの大きさ。
fn size(client: Option<Size<u32>>) -> Result<Size<i32>, Halt> {
    let Size { width, height } = client.ok_or_else(message)?;
    Ok(Size { width: i32::try_from(width).map_err(|_| message())?, height: i32::try_from(height).map_err(|_| message())? })
}

/// 帯 `hwnd` を DC `dc` へ描き始める。
///
/// # 契約
/// - 後: 作業のブロックの問い @test(sake::guests toolbarshow::the_default_host_matches_windows) @test(sake::guests toolbarpaint::the_default_host_matches_windows)
pub(super) const fn start(hwnd: Hwnd, dc: u32, aim: Aim) -> Procedure {
    ask(Request::Allocate(BLOCK), Next::Allocated(hwnd, dc, aim))
}

/// 親の DC の原点を `packed` ([`notify::shift`]) だけずらす (`back` なら戻す)。
fn offset(job: Job, packed: u32, back: bool, next: Next) -> Procedure {
    let by = notify::shift(packed);
    let by = if back { notify::reversed(by) } else { by };
    ask(Request::Call(Function::OffsetOrigin, vec![job.dc, by.x.cast_unsigned(), by.y.cast_unsigned(), 0]), next)
}

/// 親の答え `answer` (塗らせなければ 0) の後: 地を決めて、NM_CUSTOMDRAW を送るか、WM_ERASEBKGND を終える。
///
/// # 契約
/// - 後: WM_ERASEBKGND は親が塗らなければ面の色を塗ってから終わる。他は通知の大きさを尋ねる @test(sake::guests toolbarshow::the_default_host_matches_windows) @test(sake::guests toolbarshow6::the_default_host_matches_windows)
fn grounded(job: Job, answer: u32, is_flat: bool) -> Procedure {
    if job.aim == Aim::Erase {
        if !is_flat || answer == 0 {
            let rect = [i32::from(i16::MIN), i32::from(i16::MIN), i32::from(i16::MAX), i32::from(i16::MAX)];
            return ask(Request::Face { dc: job.dc, rect }, Next::Cleared(job));
        }
        return release(job);
    }
    let ground = if is_flat && answer != 0 { Ground::Parent } else { Ground::Face };
    ask(Request::Client(job.hwnd), Next::Noticing(job, ground))
}

/// 作業のブロックを返す。
const fn release(job: Job) -> Procedure {
    ask(Request::Release(job.block), Next::Freed(job))
}

/// 親に地を塗らせるかを決める。
///
/// # 契約
/// - 拒む: 無いウィンドウと状態の無い帯
/// - 後: 平らな帯で、版 6 の描画か版 5.82 の WM_ERASEBKGND なら親の中の位置を尋ね、他は地を決める @test(sake::guests toolbarshow::the_default_host_matches_windows)
fn asked(state: &mut Bars<'_>, job: Job, seen: Option<Seen>) -> Procedure {
    let is_flat = flat(seen.ok_or_else(lacking)?.style);
    let version6 = held(state.bars, job.hwnd)?.state.version6;
    if !(is_flat && version6 != (job.aim == Aim::Erase)) {
        return grounded(job, 0, is_flat);
    }
    write(&mut state.guest, job.block, &[0; 8])?;
    ask(Request::Call(Function::MapPoints, vec![job.hwnd.0, job.parent, job.block, 1]), Next::Mapped(job))
}

/// 描くものを決めて描かせる。
///
/// # 契約
/// - 拒む: 状態の無い帯、記録していないボタンの状態と様式
/// - 後: DC に描く問い @test(sake::guests toolbarpaint::the_default_host_matches_windows) @test(sake::guests toolbarpaint6::the_default_host_matches_windows)
fn draws(bars: &mut BTreeMap<u32, Bar>, job: Job, ground: Ground, style: u32, client: Size<i32>) -> Procedure {
    let bar = held(bars, job.hwnd)?;
    let (images, font) = (bar.state.images, bar.font);
    let draws = bar.state.paint(style, client, ground).ok_or_else(message)?;
    let texts = bar.state.buttons.iter().map(|button| button.label.as_ref().map(|label| label.text.clone())).collect();
    ask(Request::Paint { dc: job.dc, font, images, draws, texts }, Next::Drawn(job))
}

/// 描画の途中の一手。
///
/// # 契約
/// - 拒む: 尽きたヒープ、DC の無いバッファか BeginPaint、親の無い帯、CDRF_DODEFAULT でない NM_CUSTOMDRAW の答え、返せないブロック
/// - 失敗: 読み書きできない番地
/// - 後: 次の手。終われば 0、WM_ERASEBKGND は TRUE @test(sake::guests toolbarshow::the_default_host_matches_windows) @test(sake::guests toolbarshow6::the_default_host_matches_windows) @test(sake::guests toolbarpaint::the_default_host_matches_windows)
pub(super) fn step(state: &mut Bars<'_>, next: Next, reply: Told) -> Procedure {
    match (next, reply) {
        (Next::ScreenAllocated(hwnd), Told::Block(block)) => {
            let block = block.ok_or_else(heap)?;
            ask(Request::Call(Function::BeginPaint, vec![hwnd.0, block]), Next::Began(hwnd, block))
        }
        (Next::Began(hwnd, paint), Told::Value(dc)) => {
            if dc == 0 {
                return Err(screen());
            }
            start(hwnd, dc, Aim::Screen { paint })
        }
        (Next::Allocated(hwnd, dc, aim), Told::Block(block)) => {
            let block = block.ok_or_else(heap)?;
            write(&mut state.guest, block, &[0; notify::BYTES])?;
            ask(Request::Seen(hwnd), Next::Starting(Job { hwnd, dc, block, parent: 0, id: 0, aim, buffer: 0 }))
        }
        (Next::Starting(job), Told::Seen(seen)) => {
            let is_flat = flat(seen.ok_or_else(lacking)?.style);
            if held(state.bars, job.hwnd)?.state.version6 && is_flat {
                return ask(Request::Client(job.hwnd), Next::Sizing(job));
            }
            ask(Request::Call(Function::GetParent, vec![job.hwnd.0]), Next::Parented(job))
        }
        (Next::Sizing(job), Told::Client(client)) => {
            let size = size(client)?;
            let bytes: Vec<u8> = [0, 0, size.width, size.height].iter().flat_map(|edge| edge.to_le_bytes()).collect();
            write(&mut state.guest, job.block, &bytes)?;
            let at = notify::slot(job.block).ok_or_else(heap)?;
            ask(Request::Call(Function::BeginBuffered, vec![job.dc, job.block, 0, 0, at]), Next::Buffered(job))
        }
        (Next::Buffered(job), Told::Value(buffer)) => {
            let at = notify::slot(job.block).ok_or_else(heap)?;
            let dc = u32::from_le_bytes(state.guest.read(Va::new(at)).map_err(|_| screen())?);
            if buffer == 0 || dc == 0 {
                return Err(screen());
            }
            let job = Job { dc, buffer, ..job };
            ask(Request::Call(Function::GetParent, vec![job.hwnd.0]), Next::Parented(job))
        }
        (Next::Parented(job), Told::Value(parent)) => {
            if parent == 0 {
                return Err(lacking());
            }
            ask(Request::Call(Function::GetControlId, vec![job.hwnd.0]), Next::Identified(Job { parent, ..job }))
        }
        (Next::Identified(job), Told::Value(id)) => ask(Request::Seen(job.hwnd), Next::Asking(Job { id, ..job })),
        (Next::Asking(job), Told::Seen(seen)) => asked(state, job, seen),
        (Next::Mapped(job), Told::Value(packed)) => offset(job, packed, false, Next::Shifted(job, packed)),
        (Next::Shifted(job, by), Told::Value(_)) => ask(Request::Call(Function::Send, vec![job.parent, WM_ERASEBKGND, job.dc, 0]), Next::Erased(job, by)),
        (Next::Erased(job, by), Told::Value(answer)) => offset(job, by, true, Next::Restored(job, answer)),
        (Next::Restored(job, answer), Told::Value(_)) => ask(Request::Seen(job.hwnd), Next::Grounding(job, answer)),
        (Next::Grounding(job, answer), Told::Seen(seen)) => grounded(job, answer, flat(seen.ok_or_else(lacking)?.style)),
        (Next::Cleared(job), Told::Done) | (Next::Ended(job), Told::Value(_)) => release(job),
        (Next::Noticing(job, ground), Told::Client(client)) => {
            let notice = Notice { from: job.hwnd.0, id: job.id, dc: job.dc, client: size(client)? };
            write(&mut state.guest, job.block, &notify::custom_draw(notice))?;
            ask(Request::Call(Function::Send, vec![job.parent, WM_NOTIFY, job.id, job.block]), Next::CustomDrawn(job, ground))
        }
        (Next::CustomDrawn(job, ground), Told::Value(answer)) => {
            if answer != 0 {
                return Err(refused(Comctl32Case::ToolbarDraw));
            }
            ask(Request::Seen(job.hwnd), Next::Facing(job, ground))
        }
        (Next::Facing(job, ground), Told::Seen(seen)) => ask(Request::Client(job.hwnd), Next::Sized(job, ground, seen.ok_or_else(lacking)?.style)),
        (Next::Sized(job, ground, style), Told::Client(client)) => draws(state.bars, job, ground, style, size(client)?),
        (Next::Drawn(job), Told::Done) => {
            if job.buffer == 0 {
                return release(job);
            }
            ask(Request::Call(Function::EndBuffered, vec![job.buffer, 1]), Next::Ended(job))
        }
        (Next::Freed(job), Told::Freed(true)) => match job.aim {
            Aim::Screen { paint } => ask(Request::Call(Function::EndPaint, vec![job.hwnd.0, paint]), Next::ScreenEnded(paint)),
            Aim::Erase => done(1),
            Aim::Sent => done(0),
        },
        (Next::ScreenEnded(paint), Told::Value(_)) => ask(Request::Release(paint), Next::ScreenFreed),
        (Next::ScreenFreed, Told::Freed(true)) => done(0),
        (Next::Freed(_) | Next::ScreenFreed, Told::Freed(false)) => Err(heap()),
        _ => Err(mismatched()),
    }
}
