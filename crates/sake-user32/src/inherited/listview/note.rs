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

/// HDITEMW の HDI_WIDTH。
const HDI_WIDTH: u32 = 1;
/// NMHEADERW の pitem の位置と、後ろに置く HDITEMW の位置。
pub(crate) const HEADING_POINTER: usize = 20;
pub(crate) const HEADING_ITEM: usize = 24;
/// NMHEADERW と HDITEMW の長さ。
const HEADING_LENGTH: usize = HEADING_ITEM + 48;

/// NMLVDISPINFOA の LVITEMA の残りの欄 (iIndent から iGroup まで)。
const ITEM_REST: usize = 6;

const NM_RETURN: u32 = 0xFFFF_FFFC;

const LVN_KEYDOWN: u32 = 0xFFFF_FF65;

const LVN_INCREMENTALSEARCHA: u32 = 0xFFFF_FF5E;

const LVN_INCREMENTALSEARCHW: u32 = 0xFFFF_FF5D;

/// NMLVFINDITEM の LVFINDINFO.flags (LVFI_STRING | LVFI_SUBSTRING | LVFI_WRAP)。
const FIND_FLAGS: u32 = 0x26;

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
    Changing(Change),
    /// LVN_ITEMCHANGED (状態)。`was` は変える前の、変える欄の値。
    Changed {
        change: Change,
        was: u32,
    },
    /// 文字か利用者の値を替える前後の知らせ。
    Edited {
        /// 項目。
        item: u32,
        /// 後の知らせか。
        after: bool,
        /// uChanged。
        changed: u32,
    },
    /// LVN_INSERTITEM。
    Inserted(u32),
    /// LVN_DELETEITEM。
    Deleting(u32),
    /// LVN_DELETEALLITEMS。
    DeletingAll,
    /// LVN_KEYDOWN。
    Key(u32),
    /// NM_RETURN。
    Return,
    /// LVN_ITEMACTIVATE。
    Activate(Held),
    /// NMHDR だけの知らせ。
    Plain(u32),
    /// マウスの知らせ (NMITEMACTIVATE)。
    Clicked {
        /// 知らせの番号。
        code: u32,
        /// 項目 (無ければ -1)。
        item: u32,
        /// 副項目 (ラベルの外の列の外は -1)。
        subitem: i16,
        /// 押した所。
        x: i16,
        /// 押した所。
        y: i16,
        /// LVKF_*。
        flags: u32,
    },
    /// LVN_BEGINDRAG か LVN_BEGINRDRAG (NMLISTVIEW)。
    Dragging {
        /// 知らせの番号。
        code: u32,
        /// 項目。
        item: u32,
        /// 押した所。
        x: i16,
        /// 押した所。
        y: i16,
    },
    /// LVN_INCREMENTALSEARCH (NMLVFINDITEM)。値は打った字の番地。
    Searching(u32),
    /// HDN_ITEMCHANGINGW か HDN_ITEMCHANGEDW (NMHEADERW と後ろの HDITEMW)。
    Heading {
        /// 見出しのウィンドウ。
        header: u32,
        /// 知らせの番号。
        code: u32,
        /// 列。
        item: u32,
        /// 幅。
        width: u32,
    },
}

/// 親に文字を問う NMLVDISPINFO の中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Ask {
    /// 項目。
    pub(super) item: u32,
    /// 副項目。
    pub(super) subitem: u32,
    /// 呼び出し側の入れ物。
    pub(super) buffer: u32,
    /// 入れ物の大きさ。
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
        // iStart は 0、lParam は -1 で、親が書き換えなければ一覧が探す。
        Note::Searching(text) => {
            let code = if list.unicode { LVN_INCREMENTALSEARCHW } else { LVN_INCREMENTALSEARCHA };
            return Ok(le_bytes(&[hwnd.0, list.id, code, 0, FIND_FLAGS, text, NONE, 0, 0, 0]));
        }
        // hwndFrom は見出し、idFrom は 0。pitem は [`HEADING_ITEM`] の HDITEMW を指す (mask は HDI_WIDTH、他の欄は 0)。
        Note::Heading { header, code, item, width } => {
            let mut block = le_bytes(&[header, 0, code, item, 0, 0, HDI_WIDTH, width]);
            block.resize(HEADING_LENGTH, 0);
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
        Note::Key(_) | Note::Return | Note::Activate(_) | Note::Plain(_) | Note::Clicked { .. } | Note::Dragging { .. } | Note::Searching(_) | Note::Heading { .. } => return Err(sake::win::state("キーの知らせは NMLISTVIEW でない")),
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

/// 答えを読み戻す知らせの、手続きが戻った中身の答え。NMLVDISPINFO は pszText、NMLVFINDITEM は lvfi.lParam。
///
/// # 契約
/// - 拒む: 中身が短いか、NMLVDISPINFO で親が項目に覚えさせる LVIF_DI_SETITEM を立てたか pszText が 0 なら `None`
/// - 後: 親の答え @test(sake::guests listview::the_default_host_matches_windows) @test(sake::guests listtype::the_default_host_matches_windows)
pub(crate) fn answered(block: &[u8]) -> Option<u32> {
    /// LVIF_DI_SETITEM。
    const KEEP: u32 = 0x1000;
    let word = |index: usize| block.as_chunks::<4>().0.get(index).map(|&bytes| u32::from_le_bytes(bytes));
    if matches!(word(2)?, LVN_INCREMENTALSEARCHA | LVN_INCREMENTALSEARCHW) {
        return word(6);
    }
    (word(3)? & KEEP == 0).then(|| word(8)).flatten().filter(|&text| text != 0)
}
