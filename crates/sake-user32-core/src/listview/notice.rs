//! 一覧が親へ送る知らせの中身 (Windows 実機 guest/listview.golden・listkeys.golden・listmouse.golden・listtype.golden)。

use sake_winapi::encoding::Encoding;
use sake_num::{Absent, OrAbsent};
use sake_save::Save;

use super::keys::Held;
use super::rows::{Row, row_at};
use super::{Change, FOCUSED, mouse, next};

#[cfg(test)]
mod tests;

/// LVIF_TEXT。
const LVIF_TEXT: u32 = 0x0001;
/// LVIF_IMAGE。
const LVIF_IMAGE: u32 = 0x0002;
/// LVIF_STATE。
const LVIF_STATE: u32 = 0x0008;
/// 項目の無い番号 (-1)。
const NONE: u32 = u32::MAX;
/// HDN_ITEMCHANGINGW。
pub const HDN_ITEMCHANGING: u32 = 0xFFFF_FEC0;
/// HDN_ITEMCHANGEDW。
pub const HDN_ITEMCHANGED: u32 = 0xFFFF_FEBF;
/// LVN_ITEMACTIVATE。
pub const LVN_ITEMACTIVATE: u32 = 0xFFFF_FF8E;

/// HDITEMW の HDI_WIDTH。
const HDI_WIDTH: u32 = 1;
/// NMHEADERW の pitem の位置。
pub const HEADING_POINTER: usize = 20;
/// NMHEADERW の後ろに置く HDITEMW の位置。
pub const HEADING_ITEM: usize = 24;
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

const LVN_ITEMCHANGING: u32 = 0xFFFF_FF9C;

/// 親へ送る NMLISTVIEW の中身 (送るときの一覧の状態で作る)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Note {
    /// LVN_ITEMCHANGING (状態)。
    Changing(Change),
    /// LVN_ITEMCHANGED (状態)。`was` は変える前の、変える欄の値。
    Changed {
        /// 変えた欄。
        change: Change,
        /// 変える前の値。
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
    /// LVN_GETEMPTYTEXT ([`super::face::empty_text_bytes`])。
    EmptyText,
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
    pub item: u32,
    /// 副項目。
    pub subitem: u32,
    /// 呼び出し側の入れ物。
    pub buffer: u32,
    /// 入れ物の大きさ。
    pub room: u32,
    /// 文字を問うか。
    pub text: bool,
    /// 像の番号を問うなら、答えを書く呼び出し側の欄の番地 (問わなければ 0)。
    pub image: u32,
    /// 知らせの iImage に入れておく値。
    pub number: u32,
}

/// 知らせを送る一覧。
#[derive(Clone, Copy, Debug)]
pub struct Sender<'a> {
    /// 一覧のウィンドウ (hwndFrom)。
    pub hwnd: u32,
    /// id (idFrom)。
    pub id: u32,
    /// 親に W の知らせを送るか。
    pub encoding: Encoding,
    /// 項目。
    pub rows: &'a [Row],
}

impl Sender<'_> {
    fn row(&self, item: u32) -> Option<&Row> {
        row_at(self.rows, item)
    }
}

/// 語を並べたバイト。
fn words(words: &[u32]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for word in words {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes
}

/// 知らせ `note` の中身。知らせる項目が無ければ `None`。利用者の値は項目のもの (LVN_INSERTITEM と LVN_DELETEALLITEMS は 0)。
///
/// # 契約
/// - 後: 先頭の語は送る窓 (見出しの知らせは見出し) @test(a_notice_starts_with_its_sender) @test(sake::guests listview::the_default_host_matches_windows)
#[must_use]
pub fn bytes(list: &Sender<'_>, note: Note) -> Option<Vec<u8>> {
    let (hwnd, id) = (list.hwnd, list.id);
    let param = |item| list.row(item).map(|row| row.param);
    let item_view = |code, item, (new, old, changed): (u32, u32, u32), param| words(&[hwnd, id, code, item, 0, new, old, changed, 0, 0, param]);
    Some(match note {
        Note::Key(vk) => {
            // NMLVKEYDOWN は詰めた形で、仮想キー (2 バイト) の後の flags は 0。
            let mut block = words(&[hwnd, id, LVN_KEYDOWN]);
            block.extend(vk.to_le_bytes().into_iter().take(2));
            block.extend_from_slice(&[0; 4]);
            block
        }
        // iStart は 0、lParam は -1 で、親が書き換えなければ一覧が探す。
        Note::Searching(text) => {
            let code = list.encoding.pick(LVN_INCREMENTALSEARCHA, LVN_INCREMENTALSEARCHW);
            words(&[hwnd, id, code, 0, FIND_FLAGS, text, NONE, 0, 0, 0])
        }
        // hwndFrom は見出し、idFrom は 0。pitem は [`HEADING_ITEM`] の HDITEMW を指す (mask は HDI_WIDTH、他の欄は 0)。
        Note::Heading { header, code, item, width } => {
            let mut block = words(&[header, 0, code, item, 0, 0, HDI_WIDTH, width]);
            block.resize(HEADING_LENGTH, 0);
            block
        }
        Note::EmptyText => super::face::empty_text_bytes(list),
        Note::Return => words(&[hwnd, id, NM_RETURN]),
        Note::Plain(code) => words(&[hwnd, id, code]),
        // 実機の uNewState・uOldState・lParam は定まらない値で、ここでは 0。
        Note::Clicked { code, item, subitem, x, y, flags } => {
            let [subitem, x, y] = [subitem, x, y].map(|value| i32::from(value).cast_unsigned());
            words(&[hwnd, id, code, item, subitem, 0, 0, 0, x, y, 0, flags])
        }
        // 実機の uNewState・uOldState・uChanged・lParam は定まらない値で、ここでは 0。
        Note::Dragging { code, item, x, y } => {
            let [x, y] = [x, y].map(|value| i32::from(value).cast_unsigned());
            words(&[hwnd, id, code, item, 0, 0, 0, 0, x, y, 0])
        }
        Note::Activate(held) => {
            // 実機の uNewState・uOldState・lParam は定まらない値で、ここでは 0。ptAction はキーなら (-1, -1)。
            let mut states = Vec::new();
            for row in list.rows {
                states.push(row.state);
            }
            let focused = next(&states, None, FOCUSED).absent(Absent::NotFound, NONE);
            words(&[hwnd, id, LVN_ITEMACTIVATE, focused, 0, 0, 0, 0, NONE, NONE, 0, mouse::key_flags(held)])
        }
        Note::Changing(change) => {
            let row = list.row(change.item)?;
            item_view(LVN_ITEMCHANGING, change.item, (change.bits, change.current(row.state), LVIF_STATE), row.param)
        }
        Note::Changed { change, was } => item_view(LVN_ITEMCHANGED, change.item, (change.bits, was, LVIF_STATE), param(change.item)?),
        Note::Edited { item, after, changed } => item_view(if after { LVN_ITEMCHANGED } else { LVN_ITEMCHANGING }, item, (0, 0, changed), param(item)?),
        Note::Inserted(item) => item_view(LVN_INSERTITEM, item, (0, 0, 0), 0),
        Note::Deleting(item) => item_view(LVN_DELETEITEM, item, (0, 0, 0), param(item)?),
        Note::DeletingAll => item_view(LVN_DELETEALLITEMS, NONE, (0, 0, 0), 0),
    })
}

/// 親に文字と像の番号を問う NMLVDISPINFO の中身。問う項目が無ければ `None`。
///
/// # 契約
/// - 後: 問う欄と呼び出し側の入れ物 @test(a_text_question_names_the_item_and_the_buffer) @test(sake::guests listview::the_default_host_matches_windows)
#[must_use]
pub fn ask_bytes(list: &Sender<'_>, ask: Ask) -> Option<Vec<u8>> {
    let param = list.row(ask.item)?.param;
    let text = if ask.text { LVIF_TEXT } else { 0 };
    let asked = if ask.image == 0 { text } else { text | LVIF_IMAGE };
    let code = list.encoding.pick(LVN_GETDISPINFOA, LVN_GETDISPINFOW);
    let mut head = vec![list.hwnd, list.id, code, asked, ask.item, ask.subitem, 0, 0, ask.buffer, ask.room, ask.number, param];
    head.extend_from_slice(&[0; ITEM_REST]);
    Some(words(&head))
}

/// NMLVDISPINFO の戻りの iImage。
///
/// # 契約
/// - 後: 中身の十一番目の語、短ければ `None` @test(an_answer_is_read_from_its_own_word)
#[must_use]
pub fn image_answered(block: &[u8]) -> Option<u32> {
    block.as_chunks::<4>().0.get(10).map(|&bytes| u32::from_le_bytes(bytes))
}

/// 答えを読み戻す知らせの、手続きが戻った中身の答え。NMLVDISPINFO は pszText、NMLVFINDITEM は lvfi.lParam。
///
/// # 契約
/// - 拒む: 中身が短いか、NMLVDISPINFO で親が項目に覚えさせる LVIF_DI_SETITEM を立てたか pszText が 0 なら `None`
/// - 後: 親の答え @test(an_answer_is_read_from_its_own_word) @test(sake::guests listview::the_default_host_matches_windows) @test(sake::guests listtype::the_default_host_matches_windows)
#[must_use]
pub fn answered(block: &[u8]) -> Option<u32> {
    /// LVIF_DI_SETITEM。
    const KEEP: u32 = 0x1000;
    let word = |index: usize| block.as_chunks::<4>().0.get(index).map(|&bytes| u32::from_le_bytes(bytes));
    if matches!(word(2)?, LVN_INCREMENTALSEARCHA | LVN_INCREMENTALSEARCHW) {
        return word(6);
    }
    (word(3)? & KEEP == 0).then(|| word(8)).flatten().filter(|&text| text != 0)
}
