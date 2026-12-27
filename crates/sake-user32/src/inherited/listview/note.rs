//! 一覧が親へ送る知らせの中身 ([`super`])。

use sake::end::End;
use sake::guest::le_bytes;
use sake::win::api::unsupported;
use sake::win::args::Hwnd;
use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use sake_user32_core::listview::keys::Held;
use sake_user32_core::listview::{self as model, Change, mouse};

use super::{API, LVIF_STATE, LVIF_TEXT, LVN_ITEMACTIVATE, NONE};
use crate::User;
use crate::cases::User32Case;
use crate::inherited::Inherited;

/// NMLVDISPINFOA の LVITEMA の残りの欄 (iIndent から iGroup まで)。
const ITEM_REST: usize = 6;

const NM_RETURN: u32 = 0xFFFF_FFFC;

const LVN_KEYDOWN: u32 = 0xFFFF_FF65;

const LVN_GETDISPINFOA: u32 = 0xFFFF_FF6A;

const LVN_GETDISPINFOW: u32 = 0xFFFF_FF4F;

const LVN_DELETEALLITEMS: u32 = 0xFFFF_FF98;

const LVN_DELETEITEM: u32 = 0xFFFF_FF99;

const LVN_INSERTITEM: u32 = 0xFFFF_FF9A;

const LVN_ITEMCHANGED: u32 = 0xFFFF_FF9B;

/// LVN_* (ANSI の知らせの番号)。
const LVN_ITEMCHANGING: u32 = 0xFFFF_FF9C;

/// 親へ送る NMLISTVIEW の中身 (送るときの一覧の状態で作る)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Note {
    /// LVN_ITEMCHANGING (状態)。
    #[save(1)]
    Changing(#[save(1)] Change),
    /// LVN_ITEMCHANGED (状態)。`was` は変える前の、変える欄の値。
    #[save(2)]
    Changed {
        #[save(1)]
        change: Change,
        #[save(2)]
        was: u32,
    },
    /// 文字か利用者の値を替える前後の知らせ。
    #[save(3)]
    Edited {
        /// 項目。
        #[save(1)]
        item: u32,
        /// 後の知らせか。
        #[save(2)]
        after: bool,
        /// uChanged。
        #[save(3)]
        changed: u32,
    },
    /// LVN_INSERTITEM。
    #[save(4)]
    Inserted(#[save(1)] u32),
    /// LVN_DELETEITEM。
    #[save(5)]
    Deleting(#[save(1)] u32),
    /// LVN_DELETEALLITEMS。
    #[save(6)]
    DeletingAll,
    /// LVN_KEYDOWN。
    #[save(7)]
    Key(#[save(1)] u32),
    /// NM_RETURN。
    #[save(8)]
    Return,
    /// LVN_ITEMACTIVATE。
    #[save(9)]
    Activate(#[save(1)] Held),
    /// NMHDR だけの知らせ。
    #[save(10)]
    Plain(#[save(1)] u32),
    /// マウスの知らせ (NMITEMACTIVATE)。
    #[save(11)]
    Clicked {
        /// 知らせの番号。
        #[save(1)]
        code: u32,
        /// 項目 (無ければ -1)。
        #[save(2)]
        item: u32,
        /// 副項目 (ラベルの外の列の外は -1)。
        #[save(3)]
        subitem: i16,
        /// 押した所。
        #[save(4)]
        x: i16,
        /// 押した所。
        #[save(5)]
        y: i16,
        /// LVKF_*。
        #[save(6)]
        flags: u32,
    },
    /// LVN_BEGINDRAG か LVN_BEGINRDRAG (NMLISTVIEW)。
    #[save(12)]
    Dragging {
        /// 知らせの番号。
        #[save(1)]
        code: u32,
        /// 項目。
        #[save(2)]
        item: u32,
        /// 押した所。
        #[save(3)]
        x: i16,
        /// 押した所。
        #[save(4)]
        y: i16,
    },
}

/// 親に文字を問う NMLVDISPINFO の中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Ask {
    /// 項目。
    #[save(1)]
    pub(super) item: u32,
    /// 副項目。
    #[save(2)]
    pub(super) subitem: u32,
    /// 呼び出し側の入れ物。
    #[save(3)]
    pub(super) buffer: u32,
    /// 入れ物の大きさ。
    #[save(4)]
    pub(super) room: u32,
}

/// NMLISTVIEW の中身。
///
/// # 契約
/// - 拒む: 一覧の無いウィンドウなら `End`
/// - 後: 知らせ `note` の欄。利用者の値は項目のもの (LVN_INSERTITEM と LVN_DELETEALLITEMS は 0) @test(sake::guests listview::the_default_host_matches_windows)
pub(crate) fn note_bytes(user: &User, hwnd: Hwnd, note: Note) -> Result<Vec<u8>, End> {
    let Some(Inherited::List(list)) = user.inherited.get(&hwnd) else {
        return Err(unsupported(API, User32Case::DerivedControlState));
    };
    match note {
        Note::Key(vk) => {
            // NMLVKEYDOWN は詰めた形で、仮想キー (2 バイト) の後の flags は 0。
            let mut block = le_bytes(&[hwnd.0, list.id, LVN_KEYDOWN]);
            block.extend(vk.to_le_bytes().into_iter().take(2));
            block.extend_from_slice(&[0; 4]);
            return Ok(block);
        }
        Note::Return => return Ok(le_bytes(&[hwnd.0, list.id, NM_RETURN])),
        Note::Plain(code) => return Ok(le_bytes(&[hwnd.0, list.id, code])),
        // 実機の uNewState・uOldState・lParam は定まらない値で、ここでは 0。
        Note::Clicked { code, item, subitem, x, y, flags } => {
            let [subitem, x, y] = [subitem, x, y].map(|value| i32::from(value).cast_unsigned());
            return Ok(le_bytes(&[hwnd.0, list.id, code, item, subitem, 0, 0, 0, x, y, 0, flags]));
        }
        // 実機の uNewState・uOldState・uChanged・lParam は定まらない値で、ここでは 0。
        Note::Dragging { code, item, x, y } => {
            let [x, y] = [x, y].map(|value| i32::from(value).cast_unsigned());
            return Ok(le_bytes(&[hwnd.0, list.id, code, item, 0, 0, 0, 0, x, y, 0]));
        }
        Note::Activate(held) => {
            // 実機の uNewState・uOldState・lParam は定まらない値で、ここでは 0。ptAction はキーなら (-1, -1)。
            let focused = model::next(&list.states(), None, model::FOCUSED).absent(Absent::NotFound, NONE);
            let flags = mouse::key_flags(held);
            return Ok(le_bytes(&[hwnd.0, list.id, LVN_ITEMACTIVATE, focused, 0, 0, 0, 0, NONE, NONE, 0, flags]));
        }
        Note::Changing(_) | Note::Changed { .. } | Note::Edited { .. } | Note::Inserted(_) | Note::Deleting(_) | Note::DeletingAll => {}
    }
    let param = |item| list.row(item).map(|row| row.param).ok_or(sake::win::state("知らせる項目が無い"));
    let (code, item, new, old, changed, param) = match note {
        Note::Changing(change) => {
            let held = list.row(change.item).map(|row| row.state).ok_or(sake::win::state("知らせる項目が無い"))?;
            (LVN_ITEMCHANGING, change.item, change.bits, change.current(held), LVIF_STATE, param(change.item)?)
        }
        Note::Changed { change, was } => (LVN_ITEMCHANGED, change.item, change.bits, was, LVIF_STATE, param(change.item)?),
        Note::Edited { item, after, changed } => (if after { LVN_ITEMCHANGED } else { LVN_ITEMCHANGING }, item, 0, 0, changed, param(item)?),
        Note::Inserted(item) => (LVN_INSERTITEM, item, 0, 0, 0, 0),
        Note::Deleting(item) => (LVN_DELETEITEM, item, 0, 0, 0, param(item)?),
        Note::DeletingAll => (LVN_DELETEALLITEMS, NONE, 0, 0, 0, 0),
        Note::Key(_) | Note::Return | Note::Activate(_) | Note::Plain(_) | Note::Clicked { .. } | Note::Dragging { .. } => return Err(sake::win::state("キーの知らせは NMLISTVIEW でない")),
    };
    Ok(le_bytes(&[hwnd.0, list.id, code, item, 0, new, old, changed, 0, 0, param]))
}

/// NMLVDISPINFOA の中身。
///
/// # 契約
/// - 拒む: 一覧の無いウィンドウか、項目が無ければ `End`
/// - 後: 文字を問う欄と呼び出し側の入れ物 @test(sake::guests listview::the_default_host_matches_windows)
pub(crate) fn ask_bytes(user: &User, hwnd: Hwnd, ask: Ask) -> Result<Vec<u8>, End> {
    let Some(Inherited::List(list)) = user.inherited.get(&hwnd) else {
        return Err(unsupported(API, User32Case::DerivedControlState));
    };
    let row = list.row(ask.item).ok_or(sake::win::state("問う項目が無い"))?;
    let code = if list.unicode { LVN_GETDISPINFOW } else { LVN_GETDISPINFOA };
    let mut words = vec![hwnd.0, list.id, code, LVIF_TEXT, ask.item, ask.subitem, 0, 0, ask.buffer, ask.room, 0, row.param];
    words.extend_from_slice(&[0; ITEM_REST]);
    Ok(le_bytes(&words))
}

/// NMLVDISPINFOA の手続きが戻った中身の pszText。
///
/// # 契約
/// - 拒む: 中身が短いか、親が項目に覚えさせる LVIF_DI_SETITEM を立てたか、pszText が 0 なら `None`
/// - 後: 親の答えた文字の番地 @test(sake::guests listview::the_default_host_matches_windows)
pub(crate) fn answered(block: &[u8]) -> Option<u32> {
    /// LVIF_DI_SETITEM。
    const KEEP: u32 = 0x1000;
    let word = |index: usize| block.as_chunks::<4>().0.get(index).map(|&bytes| u32::from_le_bytes(bytes));
    (word(3)? & KEEP == 0).then(|| word(8)).flatten().filter(|&text| text != 0)
}
