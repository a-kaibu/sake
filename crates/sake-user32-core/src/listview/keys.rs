//! SysListView32 のレポート表示のキーが、項目の状態をどう変えるか。
//!
//! Windows 実機 (guest/listkeys.golden) で測った決まり:
//! - PageDown は、フォーカスが一番下の完全に見える行より上ならその行へ、そうでなければ 1 ページから 1 引いた数 (少なくとも 1) だけ
//!   下へ移る。PageUp は、フォーカスが先頭の行より下なら先頭の行へ、そうでなければ同じ数だけ上へ移る。端で止まり、フォーカスの
//!   無い一覧は一番上の一つ前にフォーカスがあるとみなす。
//! - 移るキーは、知らせを全て送った後、移る先が見えるまでだけ先頭の行を動かす ([`scroll::shown`])。空白は動かさない。
//! - 端の先へ出る上下は何もしない。Home・End・左右は、移る先がフォーカスのある項目でも選び直す。フォーカスの無い一覧では、下は
//!   先頭へ、Home と End は端へ移り、上と左右は何もしない。
//! - 空白の文字 (WM_CHAR) は、Ctrl が無ければフォーカスのある項目を選ぶ。起点は変えない。
//! - 修飾キーの無い移動は、フォーカスのある項目の選びを外し、選んだ項目の選びを全て外し、フォーカスを外してから移る先を
//!   選ぶ。親がフォーカスを手放すのを拒めば、その後は何もしない。
//! - 一つしか選べない一覧の移動は修飾キーに依らず、フォーカスを外し、選びを外し、移る先を選ぶ。
//! - Ctrl の移動はフォーカスだけを移す。
//! - Shift の移動は、選びの起点から移る先までの外の選びを外し、間を全て選んで、フォーカスを移す。起点が無ければ修飾キーの無い
//!   移動の後に、移る先のフォーカスを立て直し、移る先が起点になる。
//! - Ctrl と空白は、フォーカスのある項目の選びを入れ替え、そこを起点にする。Shift と空白は、起点からフォーカスのある項目までを
//!   選ぶ。空白だけでは何もしない。

use sake_num::{Absent, OrAbsent};
use sake_save::Save;

#[cfg(test)]
mod tests;

use super::scroll::View;
use super::{Change, FOCUSED, SELECTED, Target, Wanted, next, set_state};

/// 一覧を動かすキー。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Key {
    /// 上。
    #[save(1)]
    Up,
    /// 下。
    #[save(2)]
    Down,
    /// 先頭へ。
    #[save(3)]
    Home,
    /// 終わりへ。
    #[save(4)]
    End,
    /// 左と右 (レポート表示では同じ)。
    #[save(5)]
    Side,
    /// 空白。
    #[save(6)]
    Space,
    /// ページを上へ。
    #[save(7)]
    PageUp,
    /// ページを下へ。
    #[save(8)]
    PageDown,
}

impl Key {
    /// 仮想キー `vk` のキー。項目の状態を変えないキーは `None`。
    ///
    /// # 契約
    /// - 後: 矢印と Home・End・PageUp・PageDown・空白だけが `Some` @test(only_the_moving_keys_and_space_change_states)
    #[must_use]
    pub const fn of(vk: u32) -> Option<Key> {
        match vk {
            0x20 => Some(Key::Space),
            0x21 => Some(Key::PageUp),
            0x22 => Some(Key::PageDown),
            0x23 => Some(Key::End),
            0x24 => Some(Key::Home),
            0x25 | 0x27 => Some(Key::Side),
            0x26 => Some(Key::Up),
            0x28 => Some(Key::Down),
            _ => None,
        }
    }
}

/// Ctrl と空白の後で、一覧が受け流す文字の数。
///
/// 数は Ctrl を押した空白の WM_KEYDOWN ごとに一つ増える。親が LVN_KEYDOWN に何を返しても、フォーカスが無くても同じ。数が
/// 残る間の WM_CHAR は、どの文字でも何もせず TRUE を返して一つ減らす。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Swallow(#[save(1)] u32);

impl Swallow {
    /// 仮想キー `vk` の WM_KEYDOWN を受けた後の数。
    ///
    /// # 契約
    /// - 後: Ctrl を押した空白だけが一つ増やす @test(each_control_space_swallows_one_character) @test(sake::guests listpage::the_default_host_matches_windows)
    #[must_use]
    pub fn pressed(self, vk: u32, held: Held) -> Swallow {
        if held.control && Key::of(vk) == Some(Key::Space) { Swallow(self.0.saturating_add(1)) } else { self }
    }

    /// WM_CHAR を一つ受け流すなら、その後の数。
    ///
    /// # 契約
    /// - 後: 残りがあれば一つ減らした数、無ければ `None` @test(each_control_space_swallows_one_character)
    #[must_use]
    pub const fn taken(self) -> Option<Swallow> {
        match self.0.checked_sub(1) {
            Some(left) => Some(Swallow(left)),
            None => None,
        }
    }
}

/// 押されている修飾キー。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Held {
    /// Shift。
    #[save(1)]
    pub shift: bool,
    /// Ctrl。
    #[save(2)]
    pub control: bool,
}

/// キーを受ける一覧の状態。
#[derive(Clone, Copy, Debug)]
pub struct Listing<'a> {
    /// 項目の LVIS_* (並びの順)。
    pub states: &'a [u32],
    /// 選びの起点。
    pub mark: Option<u32>,
    /// 一つしか選べないか。
    pub single: bool,
    /// 見えている行。
    pub view: View,
}

/// フォーカスを手放した後にすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Follow {
    /// フォーカスだけを立てる。
    #[save(1)]
    Focus(#[save(1)] u32),
    /// 選んでフォーカスを立てる。`clear` なら先に選んだ項目の選びを全て外し、`refocus` なら後でフォーカスを立て直す。
    #[save(2)]
    Select {
        /// 項目。
        #[save(1)]
        item: u32,
        /// 後でフォーカスを立て直すか。
        #[save(2)]
        refocus: bool,
        /// 先に選んだ項目の選びを全て外すか。
        #[save(3)]
        clear: bool,
    },
    /// 選びの欄を `bits` にしてフォーカスを立てる (Ctrl のクリック)。
    #[save(3)]
    Marked {
        /// 項目。
        #[save(1)]
        item: u32,
        /// LVIS_SELECTED の新しい値。
        #[save(2)]
        bits: u32,
    },
}

/// キーがする手順の一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// 一つの欄を変える (拒まれても次へ進む)。
    Change(Change),
    /// 選んだ項目の選びを全て外す。
    Clear,
    /// 項目のフォーカスを外し、親が拒まなければ `then` を行う。
    Release {
        /// 項目。
        item: u32,
        /// 後で行うこと。
        then: Follow,
    },
    /// そのまま行う。
    Follow(Follow),
}

/// キーを受けた結果。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pressed {
    /// 選びの起点。
    pub mark: Option<u32>,
    /// 順に行う手順。
    pub phases: Vec<Phase>,
    /// 手順の後で見えるようにする項目。
    pub show: Option<u32>,
}

/// キー `key` の移る先。動かないなら `None`。
fn destination(states: &[u32], focus: Option<u32>, key: Key, view: View) -> Option<u32> {
    let count = u32::try_from(states.len()).ok()?;
    let target = match key {
        Key::Up => focus?.checked_sub(1),
        Key::Down => focus.map(|at| at.checked_add(1)).absent(Absent::Unset, Some(0)),
        Key::Home => Some(0),
        Key::End => count.checked_sub(1),
        Key::Side => return focus,
        Key::PageUp => return (count > 0).then(|| view.page_up(focus)),
        Key::PageDown => return count.checked_sub(1).map(|last| view.page_down(focus).min(last)),
        Key::Space => None,
    };
    target.filter(|&at| at < count)
}

/// フォーカスを `focus` から外してから `then` を行う手順。移らないなら `then` だけ。
pub(super) const fn after_release(focus: Option<u32>, to: u32, then: Follow) -> Phase {
    match focus {
        Some(item) if item != to => Phase::Release { item, then },
        _ => Phase::Follow(then),
    }
}

/// `from` と `to` の間を選ぶ手順。`outside` なら先に間の外の選びを外す。
pub(super) fn range(states: &[u32], from: u32, to: u32, outside: bool) -> Vec<Phase> {
    let (low, high) = if from < to { (from, to) } else { (to, from) };
    let change = |item, bits| Phase::Change(Change { item, mask: SELECTED, bits });
    let mut phases = Vec::new();
    for (item, &state) in (0u32..).zip(states) {
        if outside && (item < low || item > high) && state & SELECTED != 0 {
            phases.push(change(item, 0));
        }
    }
    for (item, _) in (0u32..).zip(states) {
        if item >= low && item <= high {
            phases.push(change(item, SELECTED));
        }
    }
    phases
}

/// 移る先 `to` への手順。
pub(super) fn moved(list: Listing<'_>, focus: Option<u32>, to: u32, held: Held) -> Pressed {
    let anchored = list.mark.or(Some(to));
    if list.single {
        let phase = match focus {
            Some(item) if item != to => Phase::Release { item, then: Follow::Select { item: to, refocus: false, clear: true } },
            _ => Phase::Follow(Follow::Select { item: to, refocus: false, clear: false }),
        };
        return Pressed { mark: Some(to), phases: vec![phase], show: Some(to) };
    }
    if held.shift {
        if let Some(mark) = list.mark {
            let mut phases = range(list.states, mark, to, true);
            phases.push(after_release(focus, to, Follow::Focus(to)));
            return Pressed { mark: list.mark, phases, show: Some(to) };
        }
    } else if held.control {
        return Pressed { mark: anchored, phases: vec![after_release(focus, to, Follow::Focus(to))], show: Some(to) };
    }
    let mut phases = emptied(focus);
    phases.push(after_release(focus, to, Follow::Select { item: to, refocus: held.shift, clear: false }));
    Pressed { mark: Some(to), phases, show: Some(to) }
}

/// フォーカスのある項目の選びを外し、他の選びも全て外す手順。
pub(super) fn emptied(focus: Option<u32>) -> Vec<Phase> {
    let mut phases = Vec::new();
    if let Some(item) = focus {
        phases.push(Phase::Change(Change { item, mask: SELECTED, bits: 0 }));
    }
    phases.push(Phase::Clear);
    phases
}

/// `item` の他の選んだ項目の選びを外す手順。
pub(super) fn others(states: &[u32], item: u32) -> Vec<Phase> {
    let mut phases = Vec::new();
    for (other, &state) in (0u32..).zip(states) {
        if other != item && state & SELECTED != 0 {
            phases.push(Phase::Change(Change { item: other, mask: SELECTED, bits: 0 }));
        }
    }
    phases
}

/// フォーカスのある項目 `item` で空白を押した手順。
fn spaced(list: Listing<'_>, item: u32, state: u32, held: Held) -> Pressed {
    let change = |bits| Phase::Change(Change { item, mask: SELECTED, bits });
    let mut phases = Vec::new();
    let mut mark = list.mark;
    let toggled = if state & SELECTED == 0 { SELECTED } else { 0 };
    if held.control {
        // 一つしか選べない一覧は、選ぶ前に他の選びを外す。
        if list.single && toggled == SELECTED {
            phases.extend(others(list.states, item));
        }
        phases.push(change(toggled));
        mark = Some(item);
    }
    if held.shift {
        if list.single {
            phases.extend(others(list.states, item));
            phases.push(change(SELECTED));
        } else {
            phases.extend(range(list.states, mark.absent(Absent::Unset, item), item, true));
        }
    }
    Pressed { mark, phases, show: None }
}

/// 一覧でキー `key` を押したときに行うこと。
///
/// # 契約
/// - 後: 上の決まりの手順と起点。親が何も拒まなければ、フォーカスは一つ以下で、一つしか選べない一覧の選びは一つ以下 @test(a_key_keeps_one_focus_and_single_selection) @test(a_plain_move_selects_only_the_destination) @test(a_shift_move_selects_the_range_from_the_mark) @test(sake::guests listkeys::the_default_host_matches_windows)
#[must_use]
pub fn press(list: Listing<'_>, key: Key, held: Held) -> Pressed {
    let focus = next(list.states, None, FOCUSED);
    let still = Pressed { mark: list.mark, phases: Vec::new(), show: None };
    if key == Key::Space {
        let at = focus.and_then(|item| Some((item, *list.states.get(usize::try_from(item).ok()?)?)));
        return match at {
            // 起点の無い一覧の Shift と空白は、フォーカスのある項目へ修飾キー無しで移るのと同じ。
            Some((item, _)) if held.shift && !held.control && list.mark.is_none() => Pressed { show: None, ..moved(list, Some(item), item, Held { shift: false, control: false }) },
            Some((item, state)) => spaced(list, item, state, held),
            None => still,
        };
    }
    match destination(list.states, focus, key, list.view) {
        Some(to) => moved(list, focus, to, held),
        None => still,
    }
}

/// 空白の文字を受けたときに行うこと。`control` は Ctrl が押されているか。
///
/// # 契約
/// - 後: Ctrl が無くフォーカスがあれば、その項目を選ぶ手順 (一つしか選べない一覧は他の選びを先に外す)。起点は変えない @test(a_space_character_selects_the_focused_item) @test(sake::guests listkeys::the_default_host_matches_windows)
#[must_use]
pub fn typed_space(list: Listing<'_>, control: bool) -> Pressed {
    let still = Pressed { mark: list.mark, phases: Vec::new(), show: None };
    let Some(item) = next(list.states, None, FOCUSED).filter(|_| !control) else { return still };
    let mut phases = if list.single { others(list.states, item) } else { Vec::new() };
    phases.push(Phase::Change(Change { item, mask: SELECTED, bits: SELECTED }));
    Pressed { mark: list.mark, phases, show: None }
}

/// フォーカスを手放した後の手順。
///
/// # 契約
/// - 後: 先に選びを外すなら外す手順と選ぶ手順、他は `then` だけ @test(a_key_keeps_one_focus_and_single_selection) @test(sake::guests listkeys::the_default_host_matches_windows)
#[must_use]
pub fn released(then: Follow) -> Vec<Phase> {
    match then {
        Follow::Select { item, refocus, clear: true } => vec![Phase::Clear, Phase::Follow(Follow::Select { item, refocus, clear: false })],
        Follow::Select { clear: false, .. } | Follow::Focus(_) | Follow::Marked { .. } => vec![Phase::Follow(then)],
    }
}

/// フォーカスを手放した後の手順 `follow` が、親に尋ねる組の並び。
///
/// # 契約
/// - 拒む: 範囲の外の項目なら `None`
/// - 後: フォーカスを立てるか、[`set_state`] の選んでフォーカスを立てる組 (`clear` は [`released`] が手順に分ける) @test(a_plain_move_selects_only_the_destination) @test(sake::guests listkeys::the_default_host_matches_windows)
#[must_use]
pub fn follow(states: &[u32], follow: Follow, single: bool) -> Option<Vec<super::Plan>> {
    let focus = |item| super::Plan { target: Change { item, mask: FOCUSED, bits: FOCUSED }, release: None };
    let both = Wanted { mask: FOCUSED | SELECTED, bits: FOCUSED | SELECTED };
    match follow {
        Follow::Focus(item) => Some(vec![focus(item)]),
        Follow::Marked { item, bits } => Some(vec![super::Plan { target: Change { item, mask: SELECTED, bits }, release: None }, focus(item)]),
        Follow::Select { item, refocus, clear: _ } => {
            let mut plans = set_state(states, Target::One(item), both, single)?;
            if refocus {
                plans.push(focus(item));
            }
            Some(plans)
        }
    }
}
