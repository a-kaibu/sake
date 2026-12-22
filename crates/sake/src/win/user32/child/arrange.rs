//! ゲストのクラスの子の SetWindowPos: 兄弟の並びの替え、隠れた親の中で見せること、同じ置き場所への移動。
//!
//! Windows 実機: guest/ownedtool.golden (並びの端)、guest/stdctl.golden (兄弟の後ろ、SWP_SHOWWINDOW、同じ置き場所)。

use crate::end::End;
use crate::win::api::{TRUE, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::{Reply, state};
use super::super::input::{WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
use super::super::seq::{self, Check, Done, Effect, Param, Send, Step, WindowPos};
use super::super::{Family, Hwnd, Rect};
use super::{Spot, spot};

/// SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE。
const REORDER_FLAGS: u32 = 0x0013;
/// SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW。
const REVEAL_FLAGS: u32 = 0x0057;
/// SWP_NOZORDER | SWP_NOACTIVATE (MoveWindow も同じ)。
pub(in crate::win::user32) const PLACE_FLAGS: u32 = 0x0014;
/// SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE。
const SIZE_FLAGS: u32 = 0x0016;
/// 隠れた親の中の、位置も大きさも変わらない WM_WINDOWPOSCHANGED に足される旗 (SWP_NOREDRAW・SWP_NOCLIENTSIZE・SWP_NOCLIENTMOVE)。
const UNMOVED: u32 = 0x0008 | seq::SWP_NOCLIENTSIZE | seq::SWP_NOCLIENTMOVE;

/// 兄弟の並びの中の行き先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    /// 上 (HWND_TOP)。
    Top,
    /// 下 (HWND_BOTTOM)。
    Bottom,
    /// 兄弟のすぐ下。
    Under(Hwnd),
}

/// 子の SetWindowPos の測った形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Arrangement {
    /// 並びを替える。
    Reorder(Slot),
    /// 見せる。
    Reveal,
    /// 渡した位置と大きさに置く。
    Place,
    /// 渡した大きさにする。
    Size,
}

/// SetWindowPos の後ろの窓 `after` と旗 `flags` の形。
///
/// # 契約
/// - 拒む: 旗が SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE か、後ろの窓が NULL でそれに SWP_NOZORDER | SWP_SHOWWINDOW を足した形か SWP_NOZORDER | SWP_NOACTIVATE (に SWP_NOMOVE を足した形) でなければ `None`
/// - 後: 並びを替える形の後ろの窓は、HWND_TOP なら上、HWND_BOTTOM なら下、他は兄弟の番号 @test(sake::guests ownedtool::the_default_host_matches_windows) @test(sake::guests childlate::the_default_host_matches_windows) @test(sake::guests stdctl::the_default_host_matches_windows) @kani(user_child_arrangement)
///
/// 篩型で絞らない: 語はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(u32, u32) -> Option<Arrangement>)]
pub(super) const fn arrangement(after: u32, flags: u32) -> Option<Arrangement> {
    match (after, flags) {
        (0, REORDER_FLAGS) => Some(Arrangement::Reorder(Slot::Top)),
        (1, REORDER_FLAGS) => Some(Arrangement::Reorder(Slot::Bottom)),
        (sibling, REORDER_FLAGS) => Some(Arrangement::Reorder(Slot::Under(Hwnd(sibling)))),
        (0, REVEAL_FLAGS) => Some(Arrangement::Reveal),
        (0, PLACE_FLAGS) => Some(Arrangement::Place),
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
        Slot::Under(above) => siblings.iter().skip_while(|sibling| **sibling != above).nth(1).or(siblings.last().filter(|last| **last == above))? == &hwnd,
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

/// 親 `parent` の隠れた子 `hwnd` の SetWindowPos。`request` は後ろの窓・x・y・cx・cy・旗。
///
/// # 契約
/// - 拒む: コントロール、[`arrangement`] の拒む形、見える子の並べ替え、見える親の中の他の形、並びに無い兄弟の後ろ、見えると印のある子を見せること、負の大きさ (Windows で測っていない) なら `End`。親か並びの中の子が無ければ内部の不変条件の違反
/// - 後: 渡した値の WM_WINDOWPOSCHANGING を送り、もう並びの行き先にいるか同じ置き場所ならそれで終え、他は並びを替えるか WS_VISIBLE を立てて、親のクライアントの左上からの位置の WM_WINDOWPOSCHANGED を送るか、違う置き場所なら [`super::super::place::moved_steps`] を送って TRUE を返す列を始める。最後のエラーは変えない @test(sake::guests ownedtool::the_default_host_matches_windows) @test(sake::guests stdctl::the_default_host_matches_windows) @test(sake::guests ctltwo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
/// - 順序: 並びか様式を替えてから WM_WINDOWPOSCHANGED を送る
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Hwnd, [u32; 6]) -> Result<Reply, End>)]
pub(in crate::win::user32) fn arrange(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, parent: Hwnd, request: [u32; 6]) -> Result<Reply, End> {
    const API: &str = "SetWindowPos";
    let refused = unsupported(API, User32Case::ChildWindowPos);
    let [after, x, y, cx, cy, flags] = request;
    let user = ctx.dll();
    let window = user.window(hwnd.0).ok_or(state("並べ替える子が無い"))?;
    let Some(asked) = arrangement(after, flags).filter(|_| window.role.guest_class()) else { return Err(refused) };
    // 見える親の中でも、隠れた子の並びは親が隠れているときと同じに替わる (Windows 実機 guest/childlate.golden)。
    let on_screen = if matches!(asked, Arrangement::Reorder(_)) { hwnd } else { parent };
    if super::super::family::shown(user, on_screen) {
        return Err(unsupported(API, User32Case::ChildInShownParent));
    }
    let given = [x, y, cx, cy].map(u32::cast_signed);
    let Spot { rect, place } = spot(user, hwnd)?;
    let pos = |message, rect, flags| Step::Send(Send { hwnd, message, wparam: Param::Value(0), lparam: Param::Pos(WindowPos { hwnd, after, rect, flags }), check: Check::Nothing });
    let asking = pos(WM_WINDOWPOSCHANGING, given, flags);
    let effect = match asked {
        Arrangement::Reorder(slot) => {
            let siblings = &user.window(parent.0).ok_or(state("子の親が無い"))?.children;
            match there(siblings, hwnd, slot) {
                None => return Err(refused),
                Some(true) => None,
                Some(false) => Some(Effect::Reorder { hwnd, slot }),
            }
        }
        Arrangement::Reveal if window.visible => return Err(refused),
        Arrangement::Reveal => Some(Effect::ShowChild(hwnd)),
        Arrangement::Place | Arrangement::Size => {
            let [x, y, width, height] = given;
            let corner = match asked {
                Arrangement::Size => [place[0], place[1]],
                Arrangement::Reorder(_) | Arrangement::Reveal | Arrangement::Place => [x, y],
            };
            if width < 0 || height < 0 {
                return Err(refused);
            }
            let left = rect.left.wrapping_sub(place[0]).wrapping_add(corner[0]);
            let top = rect.top.wrapping_sub(place[1]).wrapping_add(corner[1]);
            ctx.dll_mut().placing.insert(hwnd, Rect { left, top, right: left.wrapping_add(width), bottom: top.wrapping_add(height) });
            let thread = ctx.thread();
            return seq::run(ctx, thread, vec![asking, Step::MoveHidden(hwnd)], Done::Value(TRUE));
        }
    };
    let mut steps = vec![asking];
    if let Some(effect) = effect {
        steps.push(Step::Effect(effect));
        steps.push(pos(WM_WINDOWPOSCHANGED, place, flags | UNMOVED));
    }
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(TRUE))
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
pub(in crate::win::user32) fn place(user: &mut User, hwnd: Hwnd, slot: Slot) -> Result<(), End> {
    let Some(Family::Child { parent, .. }) = user.window(hwnd.0).map(|window| window.family) else {
        return Err(state("並べ替える子が無い"));
    };
    move_to(&mut user.windows.get_mut(&parent).ok_or(state("子の親が無い"))?.children, hwnd, slot);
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
mod proofs {
    use super::{Arrangement, Hwnd, Slot, arrangement};

    #[kani::proof]
    #[kani::unwind(1)]
    fn user_child_arrangement() {
        let (after, flags): (u32, u32) = (kani::any(), kani::any());
        match arrangement(after, flags) {
            Some(Arrangement::Reorder(slot)) => {
                assert_eq!(flags, 0x13);
                assert_eq!(slot, match after { 0 => Slot::Top, 1 => Slot::Bottom, other => Slot::Under(Hwnd(other)) });
            }
            Some(Arrangement::Reveal) => assert!(after == 0 && flags == 0x57),
            Some(Arrangement::Place) => assert!(after == 0 && flags == 0x14),
            Some(Arrangement::Size) => assert!(after == 0 && flags == 0x16),
            None => assert!(flags != 0x13 && (after != 0 || flags != 0x57 && flags != 0x14 && flags != 0x16)),
        }
    }
}
