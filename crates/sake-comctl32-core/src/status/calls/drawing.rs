//! 帯を DC に描く。何を描くかは [`super::super::paint`] が決める。

use sake_ordered::BTreeMap;
use sake_winapi::args::Hwnd;

use super::{Facts, Function, Next, Painting, Procedure, Request, Surface, Told, ask, done, held, mismatched, refused};
use super::super::paint::{Room, ground};
use super::super::{Status, extent, grip};
use crate::cases::Comctl32Case;

/// PAINTSTRUCT の大きさ。
pub(super) const PAINTSTRUCT: u32 = 64;

fn message() -> sake_winapi::step::Halt {
    refused(Comctl32Case::StatusMessage)
}

/// WM_ERASEBKGND (wParam の DC): 帯の地を描いて TRUE。
///
/// # 契約
/// - 拒む: 状態の無いウィンドウ
/// - 後: 地を DC に描いて TRUE @test(sake::guests statusshow::the_default_host_matches_windows) @test(sake::guests statusshow6::the_default_host_matches_windows)
pub(super) fn erase(bars: &mut BTreeMap<u32, Status>, hwnd: Hwnd, dc: u32, facts: Option<Facts>) -> Procedure {
    let size = extent(facts.ok_or_else(message)?.client);
    let version6 = held(bars, hwnd)?.version6;
    ask(Request::Draw { dc, font: None, draws: ground(size, version6), texts: Vec::new() }, Next::Answered(1))
}

/// 描く途中の一手。
///
/// # 契約
/// - 拒む: 状態の無い帯、親の無い帯、記録していない区画の形、DC の無い BeginPaint、返せないブロック
/// - 後: 帯を描いて、呼んだプログラムの DC なら 0、BeginPaint の DC なら EndPaint してブロックを返して 0 @test(sake::guests statuspaint::the_default_host_matches_windows) @test(sake::guests statusshow::the_default_host_matches_windows)
pub(super) fn painting(bars: &mut BTreeMap<u32, Status>, next: Next, reply: Told) -> Procedure {
    match (next, reply) {
        (Next::Allocated(hwnd), Told::Block(block)) => {
            let block = block.ok_or_else(|| refused(Comctl32Case::OutOfHeap))?;
            ask(Request::Call(Function::BeginPaint, vec![hwnd.0, block]), Next::Began(hwnd, block))
        }
        (Next::Began(hwnd, block), Told::Value(dc)) => {
            if dc == 0 {
                return Err(refused(Comctl32Case::ScreenDc));
            }
            ask(Request::Facts(hwnd), Next::Facing(Painting { hwnd, dc, surface: Surface::Screen(hwnd, block) }))
        }
        (Next::Facing(job), Told::Facts(facts)) => {
            let facts = facts.ok_or_else(message)?;
            let parent = facts.parent.ok_or_else(message)?;
            let bar = held(bars, job.hwnd)?;
            let width = grip(parent.style, bar.version6).ok_or_else(message)?;
            let size = extent(facts.client);
            ask(Request::Height(bar.font), Next::Heighted(job, width, size.width, size.height))
        }
        (Next::Heighted(job, grip, width, height), Told::Value(tall)) => {
            let bar = held(bars, job.hwnd)?;
            let room = Room { grip, tall: tall.cast_signed() };
            let draws = bar.paint(super::sized(width, height), room).ok_or_else(message)?;
            let texts = bar.parts.iter().map(|part| part.text.clone()).collect();
            ask(Request::Draw { dc: job.dc, font: Some(bar.font), draws, texts }, Next::Drawn(job.surface))
        }
        (Next::Drawn(Surface::Given), Told::Done) | (Next::Released, Told::Freed(true)) => done(0),
        (Next::Drawn(Surface::Screen(hwnd, block)), Told::Done) => ask(Request::Call(Function::EndPaint, vec![hwnd.0, block]), Next::Ended(block)),
        (Next::Ended(block), Told::Value(_)) => ask(Request::Release(block), Next::Released),
        (Next::Released, Told::Freed(false)) => Err(refused(Comctl32Case::OutOfHeap)),
        _ => Err(mismatched()),
    }
}
