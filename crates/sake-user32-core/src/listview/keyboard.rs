//! キーと打った字の処理のうち、一覧の状態だけで決まる分 (Windows 実機 guest/listkeys.golden・listtype.golden)。

use super::act::{Act, Todo, key_steps};
use super::keys::{self, Held, Key, Listing, Notified, Reaction};
use super::notice::Note;
use super::search;
use super::state::ListView;

#[cfg(test)]
mod tests;

/// 答えを受けた LVN_KEYDOWN。
#[derive(Clone, Copy, Debug)]
pub struct Keyed {
    /// 仮想キー。
    pub vk: u32,
    /// 押されている Shift と Ctrl。
    pub held: Held,
    /// 親が 0 でない値を答えたか。
    pub taken: bool,
    /// 項目の行の高さ (見えている行を数える)。
    pub height: u32,
}

/// WM_KEYDOWN: 親に LVN_KEYDOWN を送ってから、答えを受けてキーの動きをする。
///
/// # 契約
/// - 後: 受け流す字を数え直し、知らせと答えを待つ段 @test(a_key_is_told_to_the_parent_before_it_acts)
pub fn key_down(list: &mut ListView, vk: u32, held: Held) -> Vec<Todo> {
    list.swallow = list.swallow.pressed(vk, held);
    vec![Todo::Notify { note: Note::Key(vk), answer: true }, Todo::Then(Act::Pressed { vk, held })]
}

/// LVN_KEYDOWN の答えを受けた後の動き。
///
/// # 契約
/// - 後: [`keys::notified`] の決める動きで、親が取ったキーは何もしない @test(a_key_is_told_to_the_parent_before_it_acts) @test(return_activates_a_list_with_items) @test(a_navigation_key_moves_the_focus_and_forgets_the_typed_text)
pub fn key_answered(list: &mut ListView, Keyed { vk, held, taken, height }: Keyed) -> Vec<Todo> {
    let after = keys::notified(list.swallow, Notified { vk, held, taken, empty: list.rows.is_empty() });
    list.swallow = after.swallow;
    if after.forget_typed {
        list.search.reset();
    }
    match after.reaction {
        Reaction::Nothing => Vec::new(),
        Reaction::Activate => vec![Todo::Notify { note: Note::Return, answer: false }, Todo::Notify { note: Note::Activate(held), answer: false }],
        Reaction::Press(key) => press(list, key, held, height),
    }
}

/// 移るキーの動き。
fn press(list: &mut ListView, key: Key, held: Held, height: u32) -> Vec<Todo> {
    let view = list.view(height);
    let states = list.states();
    let pressed = keys::press(Listing { states: &states, mark: list.mark, single: list.single, view }, key, held);
    key_steps(&mut list.mark, pressed)
}

/// 打った字の列の空白の動き (Ctrl の有無)。
///
/// # 契約
/// - 後: [`keys::typed_space`] の手順の段 @test(a_typed_space_selects_the_focused_item)
pub fn typed_space(list: &mut ListView, control: bool) -> Vec<Todo> {
    let states = list.states();
    let pressed = keys::typed_space(Listing { states: &states, mark: list.mark, single: list.single, view: super::scroll::View::default() }, control);
    key_steps(&mut list.mark, pressed)
}

/// 打った字で見つけた項目。
#[derive(Clone, Copy, Debug)]
pub struct Found {
    /// 項目。
    pub item: u32,
    /// 項目の行の高さ。
    pub height: u32,
}

/// 打った字で見つけた項目を選ぶ。
///
/// # 契約
/// - 後: [`search::go`] の手順の段 @test(a_found_item_becomes_the_focus)
pub fn chosen(list: &mut ListView, Found { item, height }: Found) -> Vec<Todo> {
    let view = list.view(height);
    let states = list.states();
    let pressed = search::go(Listing { states: &states, mark: list.mark, single: list.single, view }, item);
    key_steps(&mut list.mark, pressed)
}

/// 探す順の中の位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cursor {
    /// 探す順の何番目か。
    pub rank: u32,
    /// 探し始めた項目。
    pub focus: u32,
}

/// 親の答えた LVN_INCREMENTALSEARCH の次にすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Replied {
    /// 一覧が探す。
    Search {
        /// 探し始める項目 (フォーカスのある項目)。
        focus: u32,
    },
    /// 親の答えた項目を選ぶ。
    Choose(u32),
    /// 何もしない。
    Nothing,
}

/// LVN_INCREMENTALSEARCH の答え `answer` (lvfi.lParam。-1 なら一覧が探す) の次にすること。項目の数が 32 ビットを超えたら `None`。
///
/// # 契約
/// - 後: -1 はフォーカスから探し、項目の番号はその項目を選び、他は何もしない @test(an_answer_names_an_item_or_leaves_the_search)
#[must_use]
pub fn replied(list: &ListView, answer: u32) -> Option<Replied> {
    let focus = super::next(&list.states(), None, super::FOCUSED);
    Some(match (answer, focus) {
        (u32::MAX, Some(focus)) => Replied::Search { focus },
        (item, _) if item < list.count()? => Replied::Choose(item),
        _ => Replied::Nothing,
    })
}

/// 探す順を進めた先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scan {
    /// 持つ文字が合う項目。
    Found(u32),
    /// 文字を持たないので、親に問う項目と、その探す順の位置。
    Ask {
        /// 探す順の何番目か。
        rank: u32,
        /// 項目。
        item: u32,
    },
    /// 合う項目が無い。
    Missed,
}

/// 探す順の `at.rank` 番目から、文字を持つ項目を比べる。項目の数が 32 ビットを超えたら `None`。
///
/// # 契約
/// - 後: 合う項目か、文字を持たない最初の項目か、無し @test(a_scan_stops_at_a_match_or_a_missing_text)
#[must_use]
pub fn scan(list: &ListView, at: Cursor) -> Option<Scan> {
    let query = list.search.query();
    let order = order(list, at.focus, query.after)?;
    for (rank, &item) in (0u32..).zip(&order) {
        if rank < at.rank {
            continue;
        }
        match list.row(item).and_then(|row| row.cell(0)) {
            Some(held) if search::starts(held, &query.needle) => return Some(Scan::Found(item)),
            Some(_) => {}
            None => return Some(Scan::Ask { rank, item }),
        }
    }
    Some(Scan::Missed)
}

/// 項目の数が 32 ビットを超えた。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TooMany;

/// 探す順の `at.rank` 番目の項目が、親の答えた文字 `text` で合えばその項目。
///
/// # 契約
/// - 後: 文字が打った字で始まるときだけ項目 @test(a_scan_stops_at_a_match_or_a_missing_text)
pub fn matched(list: &ListView, at: Cursor, text: &[u16]) -> Result<Option<u32>, TooMany> {
    let query = list.search.query();
    let order = order(list, at.focus, query.after).ok_or(TooMany)?;
    let item = usize::try_from(at.rank).ok().and_then(|rank| order.get(rank).copied());
    Ok(item.filter(|_| search::starts(text, &query.needle)))
}

/// 探す順の項目の並び。
fn order(list: &ListView, focus: u32, after: bool) -> Option<Vec<u32>> {
    Some(search::order(search::From { count: list.count()?, focus }, after))
}
