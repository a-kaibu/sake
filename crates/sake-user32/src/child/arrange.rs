//! ゲストのクラスの子の SetWindowPos: 兄弟の並びの替え、見せること、隠すこと、同じ置き場所への移動。
//!
//! Windows 実機: guest/ownedtool.golden (並びの端)、guest/stdctl.golden (兄弟の後ろ、SWP_SHOWWINDOW、同じ置き場所)、
//! guest/wiznext.ja-golden (SWP_NOACTIVATE の無い並べ替えの WM_CHILDACTIVATE、見えるフォームの中で見せること、他の子に覆われた子を隠すこと)。

use sake_save::Save;
use sake::end::End;
use sake::win::api::{TRUE, unsupported};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::User;
use sake::win::{Reply, state};
use super::super::input::{WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
use super::super::seq::{self, Check, Done, Effect, Param, Send, Step, WindowPos};
use super::super::{Family, Hwnd, Rect};
use super::shift::WM_CHILDACTIVATE;
use super::{Spot, spot};

/// SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE。
const REORDER_FLAGS: u32 = 0x0013;
/// SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW。
const REVEAL_FLAGS: u32 = 0x0057;
/// SWP_NOSIZE | SWP_NOMOVE。
const RAISE_FLAGS: u32 = 0x0003;
/// SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_HIDEWINDOW。
const CONCEAL_FLAGS: u32 = 0x0097;
/// WS_CLIPCHILDREN。
const WS_CLIPCHILDREN: u32 = 0x0200_0000;
/// SWP_NOZORDER | SWP_NOACTIVATE (MoveWindow も同じ)。
pub(crate) const PLACE_FLAGS: u32 = 0x0014;
/// SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE。
pub(crate) const SIZE_FLAGS: u32 = 0x0016;
/// 隠れた親の中の、位置も大きさも変わらない WM_WINDOWPOSCHANGED に足される旗 (SWP_NOREDRAW・SWP_NOCLIENTSIZE・SWP_NOCLIENTMOVE)。
const UNMOVED: u32 = 0x0008 | seq::SWP_NOCLIENTSIZE | seq::SWP_NOCLIENTMOVE;

/// 兄弟の並びの中の行き先。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Slot {
    /// 上 (HWND_TOP)。
    #[save(1)]
    Top,
    /// 下 (HWND_BOTTOM)。
    #[save(2)]
    Bottom,
    /// 兄弟のすぐ下。
    #[save(3)]
    Under(#[save(1)] Hwnd),
}

/// 子の SetWindowPos の測った形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Arrangement {
    /// 並びを替える。
    Reorder(Slot),
    /// 並びの上に置き、WM_CHILDACTIVATE を送る。
    Raise,
    /// もう並びの下にいる子を下に置き、WM_CHILDACTIVATE を送る。
    Sink,
    /// 見せる。
    Reveal,
    /// 隠す。
    Conceal,
    /// 渡した位置と大きさに置く。
    Place,
    /// 渡した大きさにする。
    Size,
}

/// SetWindowPos の後ろの窓 `after` と旗 `flags` の形。
///
/// # 契約
/// - 拒む: 旗が SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE か、後ろの窓が NULL で SWP_NOSIZE | SWP_NOMOVE か、SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE に SWP_NOZORDER と SWP_SHOWWINDOW か SWP_HIDEWINDOW を足した形か SWP_NOZORDER | SWP_NOACTIVATE (に SWP_NOMOVE を足した形) でなければ `None`
/// - 後: 並びを替える形の後ろの窓は、HWND_TOP なら上、HWND_BOTTOM なら下、他は兄弟の番号 @test(sake::guests ownedtool::the_default_host_matches_windows) @test(sake::guests childlate::the_default_host_matches_windows) @test(sake::guests stdctl::the_default_host_matches_windows) @kani(user_child_reorder_edge)
///
/// 篩型で絞らない: 語はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(u32, u32) -> Option<Arrangement>)]
pub(crate) const fn arrangement(after: u32, flags: u32) -> Option<Arrangement> {
    match (after, flags) {
        (0, REORDER_FLAGS) => Some(Arrangement::Reorder(Slot::Top)),
        (1, REORDER_FLAGS) => Some(Arrangement::Reorder(Slot::Bottom)),
        (sibling, REORDER_FLAGS) => Some(Arrangement::Reorder(Slot::Under(Hwnd(sibling)))),
        (0, RAISE_FLAGS) => Some(Arrangement::Raise),
        (1, RAISE_FLAGS) => Some(Arrangement::Sink),
        (0, REVEAL_FLAGS) => Some(Arrangement::Reveal),
        (0, CONCEAL_FLAGS) => Some(Arrangement::Conceal),
        (_, PLACE_FLAGS) => Some(Arrangement::Place),
        (0, SIZE_FLAGS) => Some(Arrangement::Size),
        _ => None,
    }
}

/// 並び `siblings` の中の `hwnd` が、もう行き先 `slot` にいるか。
///
/// # 契約
/// - 拒む: すぐ下に置く相手が並びに無いか `hwnd` 自身なら `None`
/// - 後: いれば真 @test(a_child_goes_to_its_slot_once)
///
/// 篩型で絞らない: 並びはどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[Hwnd], Hwnd, Slot) -> Option<bool>)]
fn there(siblings: &[Hwnd], hwnd: Hwnd, slot: Slot) -> Option<bool> {
    Some(match slot {
        Slot::Top => siblings.first() == Some(&hwnd),
        Slot::Bottom => siblings.last() == Some(&hwnd),
        Slot::Under(above) if above == hwnd => return None,
        Slot::Under(above) if !siblings.contains(&above) => return None,
        Slot::Under(above) => siblings.windows(2).any(|pair| *pair == [above, hwnd]),
    })
}

/// 並び `siblings` の中の `hwnd` を行き先 `slot` へ動かす。
///
/// # 契約
/// - 拒む: すぐ下に置く相手が並びに無ければ、`hwnd` を並びの上に置く ([`there`] が先に拒む形)
/// - 後: 他の兄弟の順はそのままで、`hwnd` だけが行き先に移る @test(a_child_goes_to_its_slot_once)
/// - 変える: siblings
///
/// 篩型で絞らない: 並びはどの長さでも (並べ替えるだけ)
#[flux_rs::spec(fn(&mut Vec<Hwnd>, Hwnd, Slot))]
fn move_to(siblings: &mut Vec<Hwnd>, hwnd: Hwnd, slot: Slot) {
    siblings.retain(|sibling| *sibling != hwnd);
    let index = match slot {
        Slot::Top => 0,
        Slot::Bottom => siblings.len(),
        Slot::Under(above) => siblings.iter().position(|sibling| *sibling == above).map_or(0, |index| index.saturating_add(1)),
    };
    siblings.insert(index, hwnd);
}

/// 並び `siblings` の中の `hwnd` を行き先 `slot` へ動かす段。
///
/// # 契約
/// - 拒む: 並びに無い兄弟か自身の後ろなら `ChildWindowPos`
/// - 後: もう行き先にいれば無し @test(sake::guests stdctl::the_default_host_matches_windows) @test(sake::wizard wiznext_matches_japanese_windows)
///
/// 篩型で絞らない: 並びはどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[Hwnd], Hwnd, Slot) -> Result<Option<Effect>, User32Case>)]
fn reordering(siblings: &[Hwnd], hwnd: Hwnd, slot: Slot) -> Result<Option<Effect>, User32Case> {
    match there(siblings, hwnd, slot) {
        None => Err(User32Case::ChildWindowPos),
        Some(true) => Ok(None),
        Some(false) => Ok(Some(Effect::Reorder { hwnd, slot })),
    }
}

/// 見える親 `parent` の子 `hwnd` を出し入れすると、親が描き直すか: 見せるのは、子の所を描かない (WS_CLIPCHILDREN の) 親の中なら描かない。
/// 隠すのは、並びの上の見える兄弟が全て覆っていれば描かず、見える兄弟のどれとも重ならなければ、子のあった所を描く。
///
/// # 契約
/// - 拒む: 子の所も描く親、出し入れの済んだ子、フォーカスを含む子、一部だけ重なる兄弟のある子 (Windows で測っていない) は `None`
/// - 後: 描き直すなら真 @test(sake::wizard wiznext_matches_japanese_windows) @test(sake::wizard wizedit_matches_japanese_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&User, Hwnd, Hwnd, bool) -> Option<bool>)]
fn bares(user: &User, hwnd: Hwnd, parent: Hwnd, showing: bool) -> Option<bool> {
    let (window, above) = user.window(hwnd.0).zip(user.window(parent.0))?;
    if above.style & WS_CLIPCHILDREN == 0 || window.visible() == showing {
        return None;
    }
    if showing {
        return Some(false);
    }
    let focus = user.queues.get(&window.thread).and_then(|queue| queue.focus.hwnd());
    if focus == Some(hwnd) || super::super::family::descendants(user, hwnd).into_iter().any(|child| focus == Some(child)) {
        return None;
    }
    let mut before = true;
    let mut bare = true;
    for sibling in &above.children {
        if *sibling == hwnd {
            before = false;
            continue;
        }
        let Some(other) = user.window(sibling.0).filter(|other| other.visible()) else { continue };
        if before && covers(other.window, window.window) {
            return Some(false);
        }
        bare &= apart(other.window, window.window);
    }
    bare.then_some(true)
}

/// 二つの長方形が重ならないか。
///
/// # 契約
/// - 後: 片方が他方の左・上・右・下のどれかへ外れていれば真 @kani(user_child_covers)
///
/// 篩型で絞らない: 座標はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(Rect, Rect) -> bool)]
const fn apart(one: Rect, other: Rect) -> bool {
    one.right <= other.left || other.right <= one.left || one.bottom <= other.top || other.bottom <= one.top
}

/// 長方形 `over` が長方形 `under` の全てを含むか。
///
/// # 契約
/// - 後: 四辺のどれも `under` が `over` の外へ出なければ真 @kani(user_child_covers)
///
/// 篩型で絞らない: 座標はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(Rect, Rect) -> bool)]
const fn covers(over: Rect, under: Rect) -> bool {
    over.left <= under.left && over.top <= under.top && over.right >= under.right && over.bottom >= under.bottom
}

/// 親 `parent` の子 `hwnd` の SetWindowPos。`request` は後ろの窓・x・y・cx・cy・旗。
///
/// # 契約
/// - 拒む: コントロール、[`arrangement`] の拒む形、見える子の並べ替え、並びの変わる活性化つきの HWND_BOTTOM、並びに無い兄弟の後ろ、見えると印のある子を見せること、見える親の中の [`bares`] の拒む出し入れ、隠れた親の中で隠すこと、負の大きさ (Windows で測っていない) なら `End`。親か並びの中の子が無ければ内部の不変条件の違反
/// - 後: 渡した値の WM_WINDOWPOSCHANGING を送り、SWP_NOACTIVATE の無い並べ替えなら WM_CHILDACTIVATE も送る。もう並びの行き先にいるか同じ置き場所ならそれで終え、他は並びか WS_VISIBLE を替えて (見える親の中で見せるなら、自身と見える子孫の枠と背景も描いて。隠して親が見えるなら、親の更新の領域に足して親へ WM_ERASEBKGND を送って)、親のクライアントの左上からの位置の WM_WINDOWPOSCHANGED を送るか、違う置き場所なら [`super::shift::moving`] を送って TRUE を返す列を始める。最後のエラーは変えない @test(sake::guests ownedtool::the_default_host_matches_windows) @test(sake::guests stdctl::the_default_host_matches_windows) @test(sake::guests ctltwo::the_default_host_matches_windows) @test(sake::wizard wiznext_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
/// - 順序: 並びか様式を替えてから WM_WINDOWPOSCHANGED を送る
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Hwnd, [u32; 6]) -> Result<Reply, End>)]
pub(crate) fn arrange(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, parent: Hwnd, request: [u32; 6]) -> Result<Reply, End> {
    let steps = arranged(ctx, hwnd, parent, request)?;
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(TRUE))
}

/// [`arrange`] の送る段。移す形は、移す先を覚えてから WM_WINDOWPOSCHANGING で尋ねる段になる。
///
/// # 契約
/// - 拒む: [`arrangement`] に無い形、ゲストのクラスでないウィンドウ、見える親の中の測っていない形なら `End`
/// - 後: 送る段 @test(sake::guests stdctl::the_default_host_matches_windows) @test(sake::guests defer::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 語はどの値でも (形を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Hwnd, [u32; 6]) -> Result<Vec<Step>, End>)]
pub(crate) fn arranged(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, parent: Hwnd, request: [u32; 6]) -> Result<Vec<Step>, End> {
    const API: &str = "SetWindowPos";
    let refuse = |case| unsupported(API, case);
    let [after, x, y, cx, cy, flags] = request;
    let user = ctx.dll();
    let window = user.window(hwnd.0).ok_or(state("並べ替える子が無い"))?;
    let Some(asked) = arrangement(after, flags).filter(|_| window.role.guest_class()) else { return Err(refuse(User32Case::ChildWindowPos)) };
    let above = user.window(parent.0).ok_or(state("子の親が無い"))?;
    let (siblings, client) = (&above.children, above.client());
    let inside = super::super::family::shown(user, parent);
    let given = [x, y, cx, cy].map(u32::cast_signed);
    let Spot { rect, place } = spot(user, hwnd)?;
    let pos = |message, rect, flags| Step::Send(Send { hwnd, message, wparam: Param::Value(0), lparam: Param::Pos(WindowPos { hwnd, after, rect, flags }), check: Check::Nothing });
    let mut steps = vec![pos(WM_WINDOWPOSCHANGING, given, flags)];
    let mut done = flags | UNMOVED;
    let mut bare = false;
    let effect = match asked {
        // 見える親の中でも、隠れた子の並びは親が隠れているときと同じに替わる (Windows 実機 guest/childlate.golden)。
        Arrangement::Reorder(_) | Arrangement::Raise | Arrangement::Sink if inside && window.visible() => return Err(refuse(User32Case::ChildInShownParent)),
        Arrangement::Reorder(slot) => reordering(siblings, hwnd, slot).map_err(refuse)?,
        Arrangement::Raise => {
            steps.push(Step::Send(Send::values(hwnd, WM_CHILDACTIVATE, 0, 0)));
            reordering(siblings, hwnd, Slot::Top).map_err(refuse)?
        }
        Arrangement::Sink => {
            if !there(siblings, hwnd, Slot::Bottom).unwrap_or(false) {
                return Err(refuse(User32Case::ChildWindowPos));
            }
            steps.push(Step::Send(Send::values(hwnd, WM_CHILDACTIVATE, 0, 0)));
            None
        }
        Arrangement::Reveal if window.visible() && !inside => None,
        Arrangement::Reveal if window.visible() => return Err(refuse(User32Case::ChildWindowPos)),
        Arrangement::Reveal | Arrangement::Conceal if inside => {
            bare = bares(user, hwnd, parent, asked == Arrangement::Reveal).ok_or(refuse(User32Case::ChildInShownParent))?;
            done = flags | seq::SWP_NOCLIENTSIZE | seq::SWP_NOCLIENTMOVE;
            Some(if asked == Arrangement::Reveal { Effect::ShowChild(hwnd) } else { Effect::HideChild(hwnd) })
        }
        Arrangement::Reveal => Some(Effect::ShowChild(hwnd)),
        Arrangement::Conceal => return Err(refuse(User32Case::ChildWindowPos)),
        Arrangement::Place | Arrangement::Size => {
            let target = if asked == Arrangement::Size {
                Rect { right: rect.left.wrapping_add(cx.cast_signed()), bottom: rect.top.wrapping_add(cy.cast_signed()), ..rect }
            } else {
                super::placed((client.left, client.top), [x, y, cx, cy]).map_err(refuse)?
            };
            steps = super::shift::moving(ctx, hwnd, given, flags, target);
            None
        }
    };
    if let Some(effect) = effect {
        steps.push(Step::Effect(effect));
        if inside && asked == Arrangement::Reveal {
            steps.extend(super::super::group::paint_steps(ctx.dll(), hwnd));
        }
        if bare {
            steps.extend([Step::Effect(Effect::Uncover { hwnd: parent, rect }), super::erase(parent)]);
        }
        steps.push(pos(WM_WINDOWPOSCHANGED, place, done));
    }
    Ok(steps)
}

/// 子 `hwnd` を兄弟の並びの行き先 `slot` へ動かす。
///
/// # 契約
/// - 拒む: 子でないか、親が無ければ内部の不変条件の違反
/// - 後: 他の兄弟の順はそのままで、`hwnd` だけが行き先に移る @test(sake::guests ownedtool::the_default_host_matches_windows) @test(sake::guests stdctl::the_default_host_matches_windows)
/// - 変える: user
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut User, Hwnd, Slot) -> Result<(), End>)]
pub(crate) fn place(user: &mut User, hwnd: Hwnd, slot: Slot) -> Result<(), End> {
    let Some(Family::Child { parent, .. }) = user.window(hwnd.0).map(|window| window.family) else {
        return Err(state("並べ替える子が無い"));
    };
    move_to(&mut user.windows.get_mut(parent).ok_or(state("子の親が無い"))?.children, hwnd, slot);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Hwnd, Slot, move_to, there};

    /// 動かした後は行き先にいて、他の兄弟の順は変わらない。
    #[test]
    fn a_child_goes_to_its_slot_once() {
        let [a, b, c] = [Hwnd(16), Hwnd(17), Hwnd(18)];
        for hwnd in [a, b, c] {
            for slot in [Slot::Top, Slot::Bottom, Slot::Under(a), Slot::Under(b), Slot::Under(c)] {
                let mut siblings = vec![a, b, c];
                let Some(before) = there(&siblings, hwnd, slot) else {
                    assert_eq!(slot, Slot::Under(hwnd));
                    continue;
                };
                let old = siblings.clone();
                move_to(&mut siblings, hwnd, slot);
                assert_eq!(there(&siblings, hwnd, slot), Some(true), "{hwnd:?} {slot:?}");
                assert_eq!(before, siblings == old, "{hwnd:?} {slot:?}");
                let others = |list: &[Hwnd]| list.iter().copied().filter(|other| *other != hwnd).collect::<Vec<_>>();
                assert_eq!(others(&siblings), others(&old));
            }
        }
        assert_eq!(there(&[a, b], a, Slot::Under(c)), None);
    }
}

#[cfg(kani)]
mod proofs;
