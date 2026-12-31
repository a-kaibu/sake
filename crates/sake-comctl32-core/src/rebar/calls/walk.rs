//! 帯を並べ直した後の、親への知らせと子の移動を一歩ずつ進める。

use sake_geom::Rect;
use sake_num::host_len;
use sake_ordered::BTreeMap;
use sake_winapi::args::Hwnd;
use sake_winapi::guest::{Guest, Va};

use super::{Function, Next, Procedure, Request, Seen, Walk, ask, done, held, lacking, message};
use super::super::{Change, Notice, Rebar, Step, auto_break, child_size, client_width, height, height_change, outer_height, outer_size, placing, tall};

/// SWP_NOZORDER。子を置くときは子が WM_CHILDACTIVATE を受ける (guest/rebar.golden の foreign)。
const PLACING: u32 = 0x0004;
/// 帯自身の大きさを直す SWP_NOZORDER | SWP_NOMOVE | SWP_NOACTIVATE。
const SIZING: u32 = 0x0016;
/// WM_NOTIFY。
const WM_NOTIFY: u32 = 0x004E;
/// NMREBARCHILDSIZE の中の rcChild の位置。
const CHILD_RECT: u32 = 20;

/// 帯 `hwnd` を並べ直し、終わったら `answer`。`sized` は WM_SIZE。
///
/// # 契約
/// - 後: 帯の様子の問い @test(sake::guests rebar::the_default_host_matches_windows)
pub(super) const fn arrange(hwnd: Hwnd, sized: bool, answer: u32) -> Procedure {
    ask(Request::Seen(hwnd), Next::Arranging(hwnd, sized, answer))
}

/// 帯の様子が分かったので、幅と高さを覚えて歩みを始める。
///
/// # 契約
/// - 拒む: 子でないウィンドウ、状態の無い帯、欲しい幅より広い帯
/// - 後: 歩み @test(sake::guests rebar::the_default_host_matches_windows) @test(sake::guests rebar6::the_default_host_matches_windows)
pub(super) fn arranged(bars: &mut BTreeMap<u32, Rebar>, hwnd: Hwnd, (sized, answer): (bool, u32), seen: Option<Seen>) -> Procedure {
    let seen = seen.ok_or_else(lacking)?;
    let width = client_width(seen.window, seen.style);
    let bar = held(bars, hwnd)?;
    // 欲しい幅より広い帯は測っていない。
    if !bar.fits(width) {
        return Err(message());
    }
    let placed = bar.place(width);
    let now = height(&placed);
    let change = Change { height: now != bar.height, resize: outer_height(now, seen.style) != tall(seen.window) };
    // 自分の SetWindowPos の WM_SIZE は、幅も高さも変わらない。
    if sized && width == bar.laid && !change.height && !change.resize {
        return done(answer);
    }
    let steps = bar.steps(&placed, change);
    bar.laid = width;
    bar.height = now;
    next(Walk { hwnd, steps, next: 0, answer })
}

/// 次の歩みがあれば帯の様子を尋ね、無ければ答える。
///
/// # 契約
/// - 後: 問いか答え @test(sake::guests rebar::the_default_host_matches_windows)
pub(super) fn next(walk: Walk) -> Procedure {
    if walk.next >= walk.steps.len() {
        return done(walk.answer);
    }
    let hwnd = walk.hwnd;
    ask(Request::Seen(hwnd), Next::Stepping(walk))
}

/// 次の歩みを始める。
///
/// # 契約
/// - 拒む: 子でないウィンドウ、状態の無い帯、無い帯の番号
/// - 後: 歩みの呼び出しか、知らせの構造体を置く問い @test(sake::guests rebar::the_default_host_matches_windows)
pub(super) fn stepped(bars: &mut BTreeMap<u32, Rebar>, mut walk: Walk, seen: Option<Seen>) -> Procedure {
    let Some(&step) = walk.steps.get(walk.next) else {
        return done(walk.answer);
    };
    walk.next = walk.next.wrapping_add(1);
    let seen = seen.ok_or_else(lacking)?;
    let notice = Notice { from: walk.hwnd.0, id: seen.id };
    let bar = held(bars, walk.hwnd)?;
    let (words, band) = match step {
        Step::Resize => {
            let [width, height] = outer_size(seen.window, bar.height, seen.style);
            let args = vec![walk.hwnd.0, 0, 0, 0, width, height, SIZING];
            return ask(Request::Call(Function::SetPos, args), Next::Stepped(walk));
        }
        Step::HeightChange => (height_change(notice).to_vec(), None),
        Step::AutoBreak(index) => {
            let band = bar.bands.get(host_len(index)).ok_or_else(message)?;
            (auto_break(notice, index, band).to_vec(), None)
        }
        Step::ChildSize(index) => {
            let placed = bar.place(bar.laid);
            let placed = placed.get(host_len(index)).ok_or_else(message)?;
            (child_size(notice, index, placed).to_vec(), Some(index))
        }
    };
    let bytes = words.into_iter().flat_map(u32::to_le_bytes).collect();
    ask(Request::Block(bytes), Next::Blocked(walk, band, seen.parent, seen.id))
}

/// 知らせの構造体を置いたので、親に送る。
///
/// # 契約
/// - 後: SendMessageW @test(sake::guests rebar::the_default_host_matches_windows)
pub(super) fn send(walk: Walk, band: Option<u32>, (parent, id): (Hwnd, u32), header: u32) -> Procedure {
    let args = vec![parent.0, WM_NOTIFY, id, header];
    ask(Request::Call(Function::Send, args), Next::Sent(walk, header, band))
}

/// 親への知らせが戻った。RBN_CHILDSIZE は親が返した rcChild を読んでから構造体を返す。
///
/// # 契約
/// - 失敗: 読めない番地
/// - 後: 構造体を返す問い @test(sake::guests rebar::the_default_host_matches_windows)
pub(super) fn sent(guest: &mut Guest<'_>, walk: Walk, header: u32, band: Option<u32>) -> Procedure {
    let Some(index) = band else {
        return ask(Request::Return(header), Next::Stepped(walk));
    };
    let rect = guest.words::<4>(Va::new(header.wrapping_add(CHILD_RECT)))?;
    ask(Request::Return(header), Next::Returned(walk, index, rect))
}

/// 子を親が返した矩形に置く。
///
/// # 契約
/// - 拒む: 状態の無い帯、無い帯の番号
/// - 後: SetWindowPos @test(sake::guests rebar::the_default_host_matches_windows)
pub(super) fn place(bars: &mut BTreeMap<u32, Rebar>, walk: Walk, index: u32, [left, top, right, bottom]: [u32; 4]) -> Procedure {
    let child = held(bars, walk.hwnd)?.bands.get(host_len(index)).ok_or_else(message)?.child;
    let [x, y, width, height] = placing(Rect { left, top, right, bottom });
    let args = vec![child, 0, x, y, width, height, PLACING];
    ask(Request::Call(Function::SetPos, args), Next::Stepped(walk))
}
