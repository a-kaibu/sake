//! 兄弟の窓の並びと、子の SetWindowPos の形。

use sake_num::{Absent, OrAbsent};
use sake_raster::geom::Rect;
use sake_save::Save;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 兄弟の並びの中の行き先。`W` はウィンドウの名前。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Slot<W> {
    /// 上 (HWND_TOP)。
    Top,
    /// 下 (HWND_BOTTOM)。
    Bottom,
    /// 兄弟のすぐ下。
    Under(W),
}

/// SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE。
pub const REORDER_FLAGS: u32 = 0x0013;
/// SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW。
pub const REVEAL_FLAGS: u32 = 0x0057;
/// SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE | SWP_SHOWWINDOW。
pub const RAISE_REVEAL_FLAGS: u32 = 0x0053;
/// SWP_NOSIZE | SWP_NOMOVE。
pub const RAISE_FLAGS: u32 = 0x0003;
/// SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_HIDEWINDOW。
pub const CONCEAL_FLAGS: u32 = 0x0097;
/// SWP_NOZORDER。並びを保って置き、子は活性になる (guest/rebar.golden の foreign)。
pub const PLACE_ACTIVATING_FLAGS: u32 = 0x0004;
/// SWP_NOZORDER | SWP_NOACTIVATE (MoveWindow も同じ)。
pub const PLACE_FLAGS: u32 = 0x0014;
/// SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE。
pub const SIZE_FLAGS: u32 = 0x0016;

/// 子の SetWindowPos の測った形。`W` は後ろの窓の名前。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrangement<W> {
    /// 並びを替える。
    Reorder(Slot<W>),
    /// 並びの上に置き、WM_CHILDACTIVATE を送る。
    Raise,
    /// もう並びの下にいる子を下に置き、WM_CHILDACTIVATE を送る。
    Sink,
    /// 見せる。
    Reveal,
    /// 活性にせず並びの上に置いて見せる。
    RaiseReveal,
    /// 隠す。
    Conceal,
    /// 渡した位置と大きさに置く。
    Place,
    /// 渡した位置と大きさに置き、並びの上に出して活性にする。
    PlaceRaised,
    /// 渡した大きさにする。
    Size,
}

/// SetWindowPos の、窓を並べる引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    /// 後ろの窓。
    pub after: u32,
    /// 旗。
    pub flags: u32,
}

/// SetWindowPos の引数 `asked` の形。`window` は後ろの窓の語から名前を作る。
///
/// # 契約
/// - 拒む: 後ろの窓が NULL で旗が 0 か、旗が SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE か、後ろの窓が NULL で SWP_NOSIZE | SWP_NOMOVE か、SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE に SWP_NOZORDER と SWP_SHOWWINDOW か SWP_HIDEWINDOW を足した形か SWP_NOZORDER | SWP_NOACTIVATE (に SWP_NOMOVE を足した形) でなければ `None`
/// - 後: 並びを替える形の後ろの窓は、HWND_TOP なら上、HWND_BOTTOM なら下、他は兄弟の番号 @test(sake::guests ownedtool::the_default_host_matches_windows) @test(sake::guests childlate::the_default_host_matches_windows) @test(sake::guests stdctl::the_default_host_matches_windows) @kani(user_child_reorder_edge)
#[must_use]
pub fn arrangement<W>(asked: Asked, window: impl FnOnce(u32) -> W) -> Option<Arrangement<W>> {
    match (asked.after, asked.flags) {
        (0, REORDER_FLAGS) => Some(Arrangement::Reorder(Slot::Top)),
        (1, REORDER_FLAGS) => Some(Arrangement::Reorder(Slot::Bottom)),
        (sibling, REORDER_FLAGS) => Some(Arrangement::Reorder(Slot::Under(window(sibling)))),
        (0, RAISE_FLAGS) => Some(Arrangement::Raise),
        (1, RAISE_FLAGS) => Some(Arrangement::Sink),
        (0, REVEAL_FLAGS) => Some(Arrangement::Reveal),
        (0, RAISE_REVEAL_FLAGS) => Some(Arrangement::RaiseReveal),
        (0, CONCEAL_FLAGS) => Some(Arrangement::Conceal),
        (_, PLACE_FLAGS | PLACE_ACTIVATING_FLAGS) => Some(Arrangement::Place),
        (0, 0) => Some(Arrangement::PlaceRaised),
        (0, SIZE_FLAGS) => Some(Arrangement::Size),
        _ => None,
    }
}

/// 題名の欄のある子を見せた後で枠を測り直す WM_NCCALCSIZE の WINDOWPOS の旗。`changed` は見せた WM_WINDOWPOSCHANGED の旗。
///
/// # 契約
/// - 後: `changed` の SWP_SHOWWINDOW を SWP_FRAMECHANGED と SWP_NOZORDER に替え、0x01000000 を足す (guest/childcaption.golden・childraise.golden) @test(remeasuring_drops_the_show_and_reframes)
#[must_use]
pub const fn remeasure_flags(changed: u32) -> u32 {
    const SHOWN: u32 = 0x0040;
    const REFRAMED: u32 = 0x0100_0024;
    changed & !SHOWN | REFRAMED
}

/// 並び `siblings` の中の `window` が、もう行き先 `slot` にいるか。
///
/// # 契約
/// - 拒む: すぐ下に置く相手が並びに無いか `window` 自身なら `None`
/// - 後: いれば真 @test(a_window_is_there_only_after_moving_changes_nothing)
#[must_use]
pub fn there<W: PartialEq>(siblings: &[W], window: &W, slot: &Slot<W>) -> Option<bool> {
    Some(match slot {
        Slot::Top => siblings.first() == Some(window),
        Slot::Bottom => siblings.last() == Some(window),
        Slot::Under(above) if above == window => return None,
        Slot::Under(above) if !siblings.contains(above) => return None,
        Slot::Under(above) => siblings.windows(2).any(|pair| matches!(pair, [first, second] if first == above && second == window)),
    })
}

/// 並び `siblings` の中の `window` を行き先 `slot` へ動かす。
///
/// # 契約
/// - 拒む: すぐ下に置く相手が並びに無ければ、`window` を並びの上に置く ([`there`] が先に拒む形)
/// - 後: 他の兄弟の順はそのままで、`window` だけが行き先に移る @test(a_move_takes_only_the_window_to_its_slot)
pub fn move_to<W: Copy + PartialEq>(siblings: &mut Vec<W>, window: W, slot: &Slot<W>) {
    siblings.retain(|sibling| *sibling != window);
    let index = match slot {
        Slot::Top => 0,
        Slot::Bottom => siblings.len(),
        Slot::Under(above) => siblings.iter().position(|sibling| sibling == above).map(|index| index.saturating_add(1)).absent(Absent::NotFound, 0),
    };
    siblings.insert(index, window);
}

/// 二つの長方形が重ならないか。
///
/// # 契約
/// - 後: 片方が他方の左・上・右・下のどれかへ外れていれば真 @kani(user_child_covers)
#[must_use]
pub const fn apart(one: Rect<i32>, other: Rect<i32>) -> bool {
    one.right <= other.left || other.right <= one.left || one.bottom <= other.top || other.bottom <= one.top
}

/// 長方形 `over` が長方形 `under` の全てを含むか。
///
/// # 契約
/// - 後: 四辺のどれも `under` が `over` の外へ出なければ真 @kani(user_child_covers)
#[must_use]
pub const fn covers(over: Rect<i32>, under: Rect<i32>) -> bool {
    over.left <= under.left && over.top <= under.top && over.right >= under.right && over.bottom >= under.bottom
}

/// 大きくした子が重なる兄弟との、並びと切り抜きの様式。
#[derive(Clone, Copy, Debug)]
pub struct Crossing {
    /// 兄弟が子より上にあるか。
    pub above: bool,
    /// 子に WS_CLIPSIBLINGS があるか。
    pub moved_clips: bool,
    /// 兄弟に WS_CLIPSIBLINGS があるか。
    pub sibling_clips: bool,
    /// 親に WS_CLIPCHILDREN があるか。
    pub parent_clips: bool,
}

/// 重なった兄弟の扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// 重なる所を兄弟にも描き直させる。
    Renewed,
    /// 重なる所は子と親の描き直しに含めない。
    Masked,
}

/// 大きくした子が重なる兄弟の扱い (Windows 実機 guest/movefocus.golden の onto)。
///
/// # 契約
/// - 拒む: 子を切り抜く親の中か、WS_CLIPSIBLINGS の兄弟で子が上か切り抜かない形は `None` @test(only_the_measured_crossings_are_answered)
/// - 後: 子が切り抜く上の兄弟は隠れ、他の兄弟は描き直す @test(only_the_measured_crossings_are_answered) @test(sake::guests movefocus::the_default_host_matches_windows)
#[must_use]
pub const fn crossing(at: Crossing) -> Option<Reach> {
    let hides = at.above && at.moved_clips;
    if at.parent_clips || at.sibling_clips && !hides {
        return None;
    }
    Some(if hides { Reach::Masked } else { Reach::Renewed })
}

#[cfg(test)]
mod crossing_tests {
    use super::{Crossing, Reach, crossing};
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn only_the_measured_crossings_are_answered(above: bool, moved_clips: bool, sibling_clips: bool, parent_clips: bool) {
            let answer = crossing(Crossing { above, moved_clips, sibling_clips, parent_clips });
            let hides = above && moved_clips;
            let want = if parent_clips || (sibling_clips && !hides) { None } else if hides { Some(Reach::Masked) } else { Some(Reach::Renewed) };
            prop_assert_eq!(answer, want);
        }
    }
}
