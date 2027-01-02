//! 親の答えを待って進める段と、状態だけで次の段が決まる分 (Windows 実機 guest/listview.golden・listkeys.golden)。

mod plans;
mod stages;
#[cfg(test)]
mod tests;

use sake_winapi::encoding::Encoding;
use sake_save::Save;

use plans::{moves, starts, states, unfocused};
pub use plans::{key_steps, phase_steps};
pub use stages::{Mouse, Press, Typing, Wanted};

use super::keys::{self, Follow, Held};
use super::notice::{HDN_ITEMCHANGED, Note};
use super::rows::{Column, Row};
use super::{Change, FOCUSED, Plan, SELECTED, Target, Wanted as Wish, edits, protocol, set_state};
use crate::listview::bars::Occasion;
use crate::cases::User32Case;

/// 親の答えを待って進める段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Act {
    /// 見える一覧の一つの枡を描く。`lent` は親に文字を問うた入れ物 (持つ文字は 0)。
    Cell {
        /// 項目。
        item: u32,
        /// 列。
        column: u32,
        /// 貸した入れ物。
        lent: u32,
    },
    /// 親が HDN_ITEMCHANGINGW を通したら列の幅を替える。
    Resize {
        /// 列。
        column: u32,
        /// 幅。
        width: u32,
    },
    /// 組を始める。`counts` なら、拒まれた呼び出しは FALSE。
    Start {
        /// 組。
        plan: Plan,
        /// 拒まれた呼び出しを FALSE にするか。
        counts: bool,
    },
    /// 相手の CHANGING の答えを受けた。
    Asked {
        /// 組。
        plan: Plan,
        /// 拒まれた呼び出しを FALSE にするか。
        counts: bool,
    },
    /// フォーカスを手放す項目の CHANGING の答えを受けた。
    Released {
        /// 組。
        plan: Plan,
        /// 拒まれた呼び出しを FALSE にするか。
        counts: bool,
    },
    /// 状態を `apply` で変えて、違えば `told` の欄の CHANGED を送る。
    Commit {
        /// 変える欄。
        apply: Change,
        /// 知らせる欄。
        told: Change,
    },
    /// LVM_SETITEMA の CHANGING の答えを受けた。
    Edit {
        /// 項目。
        item: u32,
        /// LVIF_*。
        mask: u32,
        /// 副項目。
        subitem: u32,
        /// 文字の番地。
        text: u32,
        /// 利用者の値。
        param: u32,
        /// `text`  の文字種。
        encoding: Encoding,
        /// 像の番号。
        image: u32,
    },
    /// 親の答えた文字を入れ物へ写す。
    Copy {
        /// 呼び出し側の入れ物。
        buffer: u32,
        /// 入れ物の大きさ。
        room: u32,
        /// 呼び出し側の受け取り方。
        wanted: Wanted,
        /// 呼び出し側が UTF-16 で受けるか。
        encoding: Encoding,
        /// 親に貸した入れ物 (無ければ 0)。
        lent: u32,
    },
    /// LVN_DELETEALLITEMS を送る。
    DeleteAll,
    /// LVN_DELETEALLITEMS の答えを受けた。
    Cleared,
    /// 終わりの項目を消す。
    DropLast,
    /// 知らせ終えた項目を消す。
    Remove(u32),
    /// 項目を足した後の LVN_INSERTITEM。
    Inserted(u32),
    /// 中身に合わせてスクロールバーの範囲を置く。
    Bars(Occasion),
    /// 枠が変わった後のクライアントに合わせて、見出し (ハンドル) を置き直す。
    Relay(u32),
    /// LVN_KEYDOWN の答えを受けた。親が 0 を返せばキーの動きをする。
    Pressed {
        /// 仮想キー。
        vk: u32,
        /// 押されていた修飾キー。
        held: Held,
    },
    /// 選んだ項目の選びを全て外す。
    Clear,
    /// フォーカスを外す CHANGING を送る。
    Release {
        /// 項目。
        item: u32,
        /// 外した後の動き。
        then: Follow,
    },
    /// その答えを受けた。
    Unfocus {
        /// 外す欄。
        change: Change,
        /// 外した後の動き。
        then: Follow,
    },
    /// フォーカスを手放した後の動き。
    Follow(Follow),
    /// キーの動きの後で、項目を見えるようにする。
    Show(u32),
    /// 親の WM_NOTIFYFORMAT の答えを受けた。
    Format,
    /// マウスのボタンの段。
    Press(Press),
    /// 打った字で項目を探す段。
    Typing(Typing),
    /// 見出しの HDM_LAYOUT の答えを書いた中身の番地。その置き場所へ見出しを置き直す。
    Lay(u32),
    /// 見出し (値は見出しのウィンドウ) の NM_CUSTOMDRAW の答えを受けた後で、見出しを描く。
    DrawHeader(u32),
}

/// 段の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Todo {
    /// 親に知らせを送る。`answer` なら答えを待つ。
    Notify {
        /// 知らせ。
        note: Note,
        /// 答えを待つか。
        answer: bool,
    },
    /// 次の段。
    Then(Act),
    /// 呼び出しの答えをこの値にして終える。
    Finish(u32),
}

/// 段が変える一覧の状態。
#[derive(Debug)]
pub struct Table<'a> {
    /// 項目。
    pub rows: &'a mut Vec<Row>,
    /// 選びの起点。
    pub mark: &'a mut Option<u32>,
    /// 先頭の行。
    pub top: &'a mut Option<u32>,
    /// 列。
    pub columns: &'a mut Vec<Column>,
    /// 親に W の知らせを送るか。
    pub encoding: &'a mut Encoding,
    /// 一つしか選べないか。
    pub single: bool,
    /// 見出しのウィンドウ。
    pub head: u32,
}

/// 進められない訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stuck {
    /// 測っていない形。
    Case(User32Case),
    /// 一覧の状態が壊れている。
    State(&'static str),
}

/// 状態だけで決まる段 `act` の続き。ゲストのメモリや窓が要る段は `None`。
///
/// # 契約
/// - 拒む: 0 でない HDN_ITEMCHANGINGW の答えは `NonDefaultAnswer`、移る先の無い動きは状態の誤り @test(a_refused_resize_stops)
/// - 後: 上の説明の順の段 @test(deleting_everything_drops_the_last_item_first) @test(sake::guests listview::the_default_host_matches_windows)
#[must_use]
pub fn advance(table: Table<'_>, act: Act, answer: u32) -> Option<Result<Vec<Todo>, Stuck>> {
    let Table { rows, mark, top, columns, encoding, single, head } = table;
    Some(Ok(match act {
        Act::Start { plan, counts } => moves(protocol::start(rows, plan, counts)),
        Act::Asked { plan, counts } => moves(protocol::asked(plan, counts, answer)),
        Act::Released { plan, .. } => moves(protocol::released(plan, answer)),
        Act::Commit { apply, told } => match protocol::commit(rows, mark, apply, told) {
            Some(was) => vec![Todo::Notify { note: Note::Changed { change: told, was }, answer: false }],
            None => Vec::new(),
        },
        Act::DeleteAll => vec![Todo::Notify { note: Note::DeletingAll, answer: true }, Todo::Then(Act::Cleared)],
        Act::Cleared if answer == 0 => vec![Todo::Then(Act::DropLast)],
        Act::Cleared => {
            rows.clear();
            *mark = None;
            *top = Some(0);
            Vec::new()
        }
        Act::DropLast => {
            let Ok(count) = u32::try_from(rows.len()) else { return Some(Err(Stuck::State("一覧の項目の数が 32 ビットを超えた"))) };
            if let Some(last) = count.checked_sub(1) {
                vec![Todo::Notify { note: Note::Deleting(last), answer: false }, Todo::Then(Act::Remove(last)), Todo::Then(Act::DropLast)]
            } else {
                *top = Some(0);
                Vec::new()
            }
        }
        Act::Remove(item) => {
            edits::remove(rows, mark, item);
            Vec::new()
        }
        Act::Resize { column, width } => {
            if answer != 0 {
                return Some(Err(Stuck::Case(User32Case::NonDefaultAnswer)));
            }
            let Some(one) = usize::try_from(column).ok().and_then(|at| columns.get_mut(at)) else { return Some(Ok(Vec::new())) };
            one.width = width;
            vec![Todo::Notify { note: Note::Heading { header: head, code: HDN_ITEMCHANGED, item: column, width }, answer: false }]
        }
        Act::Format => match edits::notice_encoding(answer) {
            Ok(chosen) => {
                *encoding = chosen;
                Vec::new()
            }
            Err(case) => return Some(Err(Stuck::Case(case))),
        },
        Act::Inserted(item) => vec![Todo::Notify { note: Note::Inserted(item), answer: false }],
        Act::Clear => {
            let Some(plans) = set_state(&states(rows), Target::All, Wish { mask: SELECTED, bits: 0 }, single) else {
                return Some(Err(Stuck::State("一覧の選びを外せない")));
            };
            starts(plans)
        }
        Act::Release { item, then } => {
            let change = Change { item, mask: FOCUSED, bits: 0 };
            vec![Todo::Notify { note: Note::Changing(change), answer: true }, Todo::Then(Act::Unfocus { change, then })]
        }
        Act::Unfocus { change, then } => unfocused(change, then, answer),
        Act::Follow(follow) => {
            let Some(plans) = keys::follow(&states(rows), follow, single) else { return Some(Err(Stuck::State("移る先の項目が無い"))) };
            starts(plans)
        }
        Act::Edit { .. } | Act::Copy { .. } | Act::Pressed { .. } | Act::Show(_) | Act::Press(_) | Act::Typing(_) | Act::Lay(_) | Act::DrawHeader(_) | Act::Bars(_) | Act::Relay(_) | Act::Cell { .. } => return None,
    }))
}
