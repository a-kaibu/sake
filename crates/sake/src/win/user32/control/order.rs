//! 見えないダイアログの中のコントロールの重ね順を SetWindowPos で替える。
//!
//! Windows 実機 (808、guest/richedit.golden の order): WM_INITDIALOG の中 (ダイアログはまだ隠れている) で、作った RICHEDIT を
//! SetWindowPos(RICHEDIT, Edit, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE | SWP_NOOWNERZORDER) で Edit の次に置くと、TRUE を返し、
//! 最後のエラーを変えず、ダイアログの手続きには何も送らない。その後の GetWindow(RICHEDIT, GW_HWNDNEXT) は Edit の次だった
//! 押しボタン。コントロールの手続きはホストのものなので、コントロール自身への WM_WINDOWPOS* はゲストからは見えない。

use crate::end::End;
use crate::win::state;
use crate::win::user32::User;
use crate::win::ctx::Ctx;
use super::super::Hwnd;
use super::super::family::{self, Family};
use super::OwnControl;

/// 測った SetWindowPos の旗 (SWP_NOSIZE | SWP_NOMOVE | SWP_NOOWNERZORDER)。
pub(in crate::win::user32) const REORDER_FLAGS: u32 = 0x0001 | 0x0002 | 0x0200;

/// コントロール `control` を同じ親の子 `after` の次に置けるか: 二つが別の、同じ見えない親の子なら、その親。
///
/// # 契約
/// - 拒む: 同じ見えない親の別の子同士でなければ `None`
/// - 後: 同じ見えない親の別の子同士ならその親 @test(sake::guests richedit::the_default_host_matches_windows)
#[must_use]
pub(in crate::win::user32) fn reorderable(user: &User, control: OwnControl, after: OwnControl) -> Option<Hwnd> {
    let parent_of = |hwnd: Hwnd| match user.window(hwnd.0).map(|window| window.family) {
        Some(Family::Child { parent, .. }) => Some(parent),
        Some(Family::Top | Family::Owned { .. }) | None => None,
    };
    let parent = parent_of(control.hwnd())?;
    (control != after && parent_of(after.hwnd()) == Some(parent) && !family::shown(user, parent)).then_some(parent)
}

/// [`reorderable`] の親 `parent` の子の並びで、`control` を `after` の次に移す。
///
/// # 契約
/// - 前: [`reorderable`] が `parent` を返した @caller
/// - 拒む: 親か子が並びに無ければ内部の不変条件の違反
/// - 後: 子の並びの他の順はそのままで、`control` が `after` のすぐ後 @test(control_moves_right_after_the_sibling)
/// - 変える: ctx
/// - 失敗: 何も変えない
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, OwnControl, OwnControl) -> Result<(), End>)]
pub(in crate::win::user32) fn reorder(ctx: &mut Ctx<'_, '_, User>, parent: Hwnd, control: OwnControl, after: OwnControl) -> Result<(), End> {
    let children = &mut ctx.dll_mut().windows.get_mut(&parent).ok_or(state("子の親が無い"))?.children;
    placed_after(children, control.hwnd(), after.hwnd()).ok_or(state("子が親の並びに無い"))
}

/// 並び `children` で `moved` を `after` のすぐ後に移す。
///
/// # 契約
/// - 拒む: どちらかが並びに無いか同じなら `None` で何も変えない
/// - 後: 他の順はそのままで `moved` が `after` のすぐ後 @test(control_moves_right_after_the_sibling)
/// - 変える: children
/// - 失敗: 何も変えない
fn placed_after(children: &mut Vec<Hwnd>, moved: Hwnd, after: Hwnd) -> Option<()> {
    if moved == after {
        return None;
    }
    let from = children.iter().position(|&child| child == moved)?;
    let at = children.iter().position(|&child| child == after)?;
    let to = reinsert_at(from, at)?;
    children.remove(from);
    children.insert(to, moved);
    Some(())
}

/// 並びの `from` の子を抜いてから、元の `at` の子のすぐ後に入れ直す位置。`from` を抜くと、それより後ろの子は一つ前に詰まる。
///
/// # 契約
/// - 拒む: `from == at` か、入れ直す位置が usize を超えれば `None`
/// - 後: `from < at` なら `at`、`from > at` なら `at + 1` @kani(reorder_index) @test(control_moves_right_after_the_sibling)
///
/// 篩型で絞らない: 位置は並びの位置 (position が返す)
#[flux_rs::spec(fn(usize, usize) -> Option<usize>)]
const fn reinsert_at(from: usize, at: usize) -> Option<usize> {
    if from == at {
        None
    } else if from < at {
        Some(at)
    } else {
        at.checked_add(1)
    }
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    use super::{Hwnd, placed_after};

    /// 終わりの子を前の子の次に、前の子を後ろの子の次に移せ、無い子と同じ子は何も変えない。
    #[test]
    fn control_moves_right_after_the_sibling() {
        let (edit, ok, rich) = (Hwnd(1), Hwnd(2), Hwnd(3));
        let mut children = vec![edit, ok, rich];
        assert_eq!(placed_after(&mut children, rich, edit), Some(()));
        assert_eq!(children, vec![edit, rich, ok]);
        assert_eq!(placed_after(&mut children, edit, ok), Some(()));
        assert_eq!(children, vec![rich, ok, edit]);
        assert_eq!(placed_after(&mut children, edit, Hwnd(9)), None);
        assert_eq!(placed_after(&mut children, edit, edit), None);
        assert_eq!(children, vec![rich, ok, edit]);
    }
}
