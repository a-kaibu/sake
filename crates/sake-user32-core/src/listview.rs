//! SysListView32 (comctl32 5.82) の項目の状態の変え方。
//!
//! Windows 実機 (guest/listview.golden) で測った決まり:
//! - 状態を一つ変えるときは、親に LVN_ITEMCHANGING (変える欄だけの新旧) を送り、親が 0 を返せば変えて、値が違うときだけ
//!   LVN_ITEMCHANGED を送る。
//! - フォーカスを別の項目へ移すときは、移す先の CHANGING の後に、今の項目のフォーカスを外す CHANGING と CHANGED を送り、
//!   その後で移す先を変える。
//! - 一つしか選べない一覧で項目を選ぶときは、先に他の選んだ項目かフォーカスのある項目の選びを外す。選んだ状態の項目を足すと
//!   きは、その前にも選んだ項目の選びを外す。
//! - 親がフォーカスを手放すのを拒むと、フォーカスは移らず、相手の他の欄だけが変わる (知らせの欄は尋ねたまま)。
//! - -1 (全ての項目) で選ぶときとフォーカスを外すときは全ての項目に CHANGING を送り、選びを外すときは選んだ項目だけに送る。
//!   親が一つを拒んでも TRUE。一つしか選べない一覧の全ての選びは何もせず FALSE。
//! - 項目を消すときは、先に選びを外し、フォーカスがあって他の項目があれば次の (終わりなら前の) 項目へ移してから LVN_DELETEITEM を
//!   送る。

use sake_save::Save;

pub mod keys;
#[cfg(test)]
mod tests;

/// LVIS_FOCUSED。
pub const FOCUSED: u32 = 0x0001;
/// LVIS_SELECTED。
pub const SELECTED: u32 = 0x0002;

/// 項目一つの状態の欄の変え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Change {
    /// 項目。
    #[save(1)]
    pub item: u32,
    /// 変える欄。
    #[save(2)]
    pub mask: u32,
    /// 変える欄の新しい値。
    #[save(3)]
    pub bits: u32,
}

impl Change {
    /// 状態 `state` に当てた後の状態。
    ///
    /// # 契約
    /// - 後: 変える欄だけが `bits` の値になる @test(a_change_touches_only_its_bits)
    ///
    /// 篩型で絞らない: 状態はどの値でも (ビットを比べるだけ)
    #[must_use]
    pub const fn applied(self, state: u32) -> u32 {
        state & !self.mask | self.bits & self.mask
    }

    /// フォーカスの欄を除いた変え方 (親がフォーカスを手放すのを拒んだとき)。
    ///
    /// # 契約
    /// - 後: 変える欄から LVIS_FOCUSED を除いたもの @test(a_change_touches_only_its_bits)
    ///
    /// 篩型で絞らない: 欄はどの値でも (ビットを比べるだけ)
    #[must_use]
    pub const fn without_focus(self) -> Change {
        Change { item: self.item, mask: self.mask & !FOCUSED, bits: self.bits }
    }

    /// 状態 `state` の、変える欄の値 (知らせの uOldState)。
    ///
    /// # 契約
    /// - 後: 変える欄だけの値 @test(a_change_touches_only_its_bits)
    ///
    /// 篩型で絞らない: 状態はどの値でも (ビットを比べるだけ)
    #[must_use]
    pub const fn current(self, state: u32) -> u32 {
        Mask(self.mask).of(state)
    }
}

/// 状態の欄の組: 変える欄と、その新しい値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wanted {
    /// 変える欄。
    pub mask: u32,
    /// 新しい値。
    pub bits: u32,
}

impl Wanted {
    /// 持っている欄 (フォーカスと選び) の他を含まないか。
    ///
    /// # 契約
    /// - 後: `mask` が LVIS_FOCUSED と LVIS_SELECTED だけなら真 @test(only_focus_and_selection_are_held)
    ///
    /// 篩型で絞らない: 欄はどの値でも (ビットを比べるだけ)
    #[must_use]
    pub const fn held(self) -> bool {
        held(self.mask)
    }

    /// 一つしか選べない一覧の全ての項目の選び (何もせず FALSE) か。
    ///
    /// # 契約
    /// - 後: 選びを立てる欄と値なら真 @test(only_focus_and_selection_are_held)
    ///
    /// 篩型で絞らない: 欄はどの値でも (ビットを比べるだけ)
    #[must_use]
    pub const fn selects(self) -> bool {
        self.mask & self.bits & SELECTED != 0
    }
}

/// `bits` が LVIS_FOCUSED (LVNI_FOCUSED) と LVIS_SELECTED (LVNI_SELECTED) の他を含まないか。
///
/// # 契約
/// - 後: 二つの旗の他が無ければ真 @test(only_focus_and_selection_are_held)
///
/// 篩型で絞らない: 欄はどの値でも (ビットを比べるだけ)
#[must_use]
pub const fn held(bits: u32) -> bool {
    bits & !(FOCUSED | SELECTED) == 0
}

/// 見る状態の欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mask(pub u32);

impl Mask {
    /// 状態 `state` の、この欄の値。
    ///
    /// # 契約
    /// - 後: この欄だけの値 @test(a_change_touches_only_its_bits)
    ///
    /// 篩型で絞らない: 状態はどの値でも (ビットを比べるだけ)
    #[must_use]
    pub const fn of(self, state: u32) -> u32 {
        state & self.0
    }
}

/// LVS_SINGLESEL。
const LVS_SINGLESEL: u32 = 0x0004;
/// LVS_SHOWSELALWAYS (描き方だけを変える)。
const LVS_SHOWSELALWAYS: u32 = 0x0008;

/// ウィンドウの様式の、一覧の扱いを変える欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Style {
    /// 一つしか選べないか。
    pub single: bool,
    /// 扱いを変えない欄を除いた残りの様式。
    pub rest: u32,
}

/// ウィンドウの様式 `style` を分ける。
///
/// # 契約
/// - 後: LVS_SINGLESEL と LVS_SHOWSELALWAYS を除いた残りと、LVS_SINGLESEL の有無 @test(the_style_splits_into_selection_and_the_rest)
///
/// 篩型で絞らない: 様式はどの値でも (ビットを比べるだけ)
#[must_use]
pub const fn style(style: u32) -> Style {
    Style { single: style & LVS_SINGLESEL != 0, rest: style & !(LVS_SINGLESEL | LVS_SHOWSELALWAYS) }
}

/// 文字と利用者の値を替えた後の知らせの uChanged: 文字の欄は替えるといつも、利用者の値の欄は値が違うときだけ。
///
/// # 契約
/// - 後: LVIF_TEXT と、違えば LVIF_PARAM。何も替えなければ 0 @test(an_edit_reports_text_always_and_the_value_only_when_it_differs)
///
/// 篩型で絞らない: 欄はどの値でも (ビットを比べるだけ)
#[must_use]
pub const fn edited(mask: u32, value_differs: bool) -> u32 {
    let text = mask & 0x0001;
    if value_differs && mask & 0x0004 != 0 { text | 0x0004 } else { text }
}

/// 親に尋ねてから行う一組: `target` の CHANGING の後に、`release` があればそれを済ませて、`target` を変える。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Plan {
    /// 変える項目。
    #[save(1)]
    pub target: Change,
    /// 先にフォーカスを手放す項目。
    #[save(2)]
    pub release: Option<Change>,
}

/// 状態を変える相手。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// 全ての項目 (番号 -1)。
    All,
    /// 一つの項目。
    One(u32),
}

/// 全ての項目の状態の欄のうち、番号の小さい方から数えた、`bits` のどれかが立つ項目の番号。`after` があればその後ろから。
///
/// # 契約
/// - 後: `bits` が 0 なら `after` の次の項目、他は `bits` のどれかが立つ最初の項目。無ければ `None` @test(next_item_is_the_first_match_after_the_start)
///
/// 篩型で絞らない: どの列でも (比べるだけ)
#[must_use]
pub fn next(states: &[u32], after: Option<u32>, bits: u32) -> Option<u32> {
    (0u32..).zip(states).find(|&(at, &state)| after.is_none_or(|from| at > from) && (bits == 0 || state & bits != 0)).map(|(at, _)| at)
}

/// `bits` のどれかが立つ項目の数。
///
/// # 契約
/// - 後: 立つ項目の数 (32 ビットに入らなければ `None`) @test(next_item_is_the_first_match_after_the_start)
///
/// 篩型で絞らない: どの列でも (数えるだけ)
#[must_use]
pub fn count(states: &[u32], bits: u32) -> Option<u32> {
    u32::try_from(states.iter().filter(|&&state| state & bits != 0).count()).ok()
}

/// フォーカスを持つ項目。
fn focused(states: &[u32]) -> Option<u32> {
    next(states, None, FOCUSED)
}

/// LVM_SETITEMSTATE の、親に尋ねる組の並び。`single` は一つしか選べない一覧か。
///
/// # 契約
/// - 拒む: 範囲の外の項目か、全ての項目にフォーカスを立てるか、全ての項目のフォーカスと選びを一緒に外すなら `None`
/// - 後: 上の決まりの順の組。一つしか選べない一覧の全ての選びは空 @test(a_plan_leaves_one_focus_and_respects_single_selection) @test(sake::guests listview::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (拒むか組を作る)
#[must_use]
pub fn set_state(states: &[u32], target: Target, wanted: Wanted, single: bool) -> Option<Vec<Plan>> {
    let (mask, bits) = (wanted.mask, Mask(wanted.mask).of(wanted.bits));
    let change = |item| Change { item, mask, bits };
    let plain = |target| Plan { target, release: None };
    match target {
        Target::All => {
            if bits & FOCUSED != 0 {
                return None;
            }
            if bits & SELECTED != 0 {
                if single {
                    return Some(Vec::new());
                }
                let mut plans = Vec::new();
                for (item, _) in (0u32..).zip(states) {
                    plans.push(plain(change(item)));
                }
                return Some(plans);
            }
            if mask & FOCUSED != 0 && mask != FOCUSED {
                return None;
            }
            let every = mask == FOCUSED;
            let mut plans = Vec::new();
            for (item, &state) in (0u32..).zip(states) {
                if every || state & mask != 0 {
                    plans.push(plain(change(item)));
                }
            }
            Some(plans)
        }
        Target::One(item) => {
            let at = usize::try_from(item).ok()?;
            let &state = states.get(at)?;
            let mut plans = Vec::new();
            if single && bits & SELECTED != 0 {
                for (other, &held) in (0u32..).zip(states) {
                    if other != item && held & (SELECTED | FOCUSED) != 0 {
                        plans.push(plain(Change { item: other, mask: SELECTED, bits: 0 }));
                    }
                }
            }
            let release = (bits & FOCUSED != 0 && state & FOCUSED == 0).then(|| focused(states)).flatten().map(|held| Change { item: held, mask: FOCUSED, bits: 0 });
            plans.push(Plan { target: change(item), release });
            Some(plans)
        }
    }
}

/// 状態を持たせて足した項目 `item` の、親に尋ねる組の並び。`states` は足した項目 (状態 0) を含む。
///
/// # 契約
/// - 拒む: [`set_state`] の拒むもの
/// - 後: 一つしか選べない一覧で選んで足すなら先に選んだ項目を外し、その後の状態の [`set_state`] @test(an_insert_deselects_first_on_a_single_selection) @test(sake::guests listview::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (拒むか組を作る)
#[must_use]
pub fn inserted(states: &[u32], item: u32, wanted: Wanted, single: bool) -> Option<Vec<Plan>> {
    if !single || !wanted.selects() {
        return set_state(states, Target::One(item), wanted, single);
    }
    let mut after = states.to_vec();
    let mut plans = Vec::new();
    for (other, state) in (0u32..).zip(&mut after) {
        if other != item && *state & SELECTED != 0 {
            let target = Change { item: other, mask: SELECTED, bits: 0 };
            *state = target.applied(*state);
            plans.push(Plan { target, release: None });
        }
    }
    plans.extend(set_state(&after, Target::One(item), wanted, single)?);
    Some(plans)
}

/// 項目 `item` を消す前の、親に尋ねる組の並び。
///
/// # 契約
/// - 拒む: 範囲の外なら `None`
/// - 後: 選びを外し、フォーカスがあれば次の (終わりなら前の) 項目へ移す組 @test(a_delete_moves_the_focus_to_a_neighbour) @test(sake::guests listview::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも (拒むか組を作る)
#[must_use]
pub fn delete(states: &[u32], item: u32) -> Option<Vec<Plan>> {
    let &state = states.get(usize::try_from(item).ok()?)?;
    let mut plans = vec![Plan { target: Change { item, mask: SELECTED, bits: 0 }, release: None }];
    if state & FOCUSED != 0 {
        let release = Change { item, mask: FOCUSED, bits: 0 };
        let beyond = item.checked_add(1).filter(|&next| usize::try_from(next).is_ok_and(|next| next < states.len()));
        if let Some(neighbour) = beyond.or_else(|| item.checked_sub(1)) {
            plans.push(Plan { target: Change { item: neighbour, mask: FOCUSED, bits: FOCUSED }, release: Some(release) });
        }
    }
    Some(plans)
}

/// 位置 `at` に項目を足した後の、選びの起点。
///
/// # 契約
/// - 後: 起点以前に足せば一つ後ろ @test(the_mark_follows_its_item)
#[must_use]
pub const fn mark_inserted(mark: Option<u32>, at: u32) -> Option<u32> {
    match mark {
        Some(held) if at <= held => held.checked_add(1),
        other => other,
    }
}

/// 消した項目の位置と、残った項目の数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Removed {
    /// 消した位置。
    pub at: u32,
    /// 残った数。
    pub left: u32,
}

/// 項目を消した後の、選びの起点。
///
/// # 契約
/// - 後: 起点より前を消せば一つ前、他は同じ位置。残った項目の終わりを越えれば終わりの項目、項目が無ければ起点は無い @test(the_mark_follows_its_item)
#[must_use]
pub fn mark_deleted(mark: Option<u32>, removed: Removed) -> Option<u32> {
    let held = mark?;
    let moved = if removed.at < held { held.checked_sub(1)? } else { held };
    removed.left.checked_sub(1).map(|last| moved.min(last))
}
