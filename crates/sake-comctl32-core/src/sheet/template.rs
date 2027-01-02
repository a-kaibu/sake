//! プロパティシートの枠のダイアログのひな形 (DLGTEMPLATE)。PSCB_PRECREATE の呼び返しへ、書き換えられる形で渡すもの。
//!
//! Windows 実機 (guest/sheet.h の template、en-US): 様式 0x90C820C4、位置 (20, 20)、大きさ 220x140、題名は空、"MS Shell Dlg" の
//! 8 ポイント。部品は OK・Cancel・&Apply・Help の押しボタンと、タブのコントロール。

/// 枠の様式。
const STYLE: u32 = 0x90C8_20C4;
/// 右上の疑問符を付ける様式。
const DS_CONTEXTHELP: u32 = 0x2000;
/// 枠の位置と大きさ (ダイアログの単位)。
const FRAME: [u16; 4] = [20, 20, 220, 140];
/// 書体の大きさ (ポイント)。
const POINTS: u16 = 8;
/// 書体の名前。
const FACE: &str = "MS Shell Dlg";
/// 押しボタンのクラスの番号 (0xFFFF の後の語)。
const BUTTON_CLASS: u16 = 0x0080;

/// ウィザードの枠の位置と大きさ。
const WIZARD_FRAME: [u16; 4] = [20, 20, 290, 46];
/// 静的な部品のクラスの番号。
const STATIC_CLASS: u16 = 0x0082;

/// 部品のクラス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Class {
    /// 番号の決まったクラス (押しボタンか静的)。
    Number(u16),
    /// 名前のクラス。
    Named(&'static str),
}

/// 部品の一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Item {
    /// 様式。
    style: u32,
    /// 位置と大きさ (ダイアログの単位)。
    place: [u16; 4],
    /// 番号。
    id: u16,
    /// クラス。
    class: Class,
    /// 文字。
    text: &'static str,
}

const fn button(style: u32, x: u16, id: u16, text: &'static str) -> Item {
    Item { style, place: [x, 122, 50, 14], id, class: Class::Number(BUTTON_CLASS), text }
}

/// ひな形の部品 (並びはそのまま作る順)。
const ITEMS: [Item; 5] = [
    button(0x5003_0001, 4, 1, "OK"),
    button(0x5001_0000, 58, 2, "Cancel"),
    button(0x5801_0000, 112, 12321, "&Apply"),
    button(0x5003_0000, 166, 9, "Help"),
    Item { style: TAB_STYLE, place: [4, 4, 212, 114], id: 12320, class: Class::Named("SysTabControl32"), text: "" },
];

const fn lower(style: u32, x: u16, id: u16, text: &'static str) -> Item {
    Item { style, place: [x, 26, 50, 14], id, class: Class::Number(BUTTON_CLASS), text }
}

const fn line(style: u32, place: [u16; 4], id: u16) -> Item {
    Item { style, place, id, class: Class::Number(STATIC_CLASS), text: "" }
}

/// ウィザードのひな形の部品 (並びはそのまま作る順)。
const WIZARD_ITEMS: [Item; 8] = [
    Item { style: 0x5802_0000, place: [7, 7, 276, 3], id: 12320, class: Class::Named("SysTabControl32"), text: "" },
    line(0x5000_1000, [7, 17, 276, 1], 12326),
    lower(0x5001_0000, 12, 12323, "< &Back"),
    lower(0x5001_0001, 62, 12324, "&Next >"),
    lower(0x5001_0000, 119, 12325, "Finish"),
    lower(0x5001_0000, 176, 2, "Cancel"),
    lower(0x5003_0000, 233, 9, "Help"),
    line(0x5000_1000, [0, 35, 290, 1], 12327),
];

fn word(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn dword(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn text(out: &mut Vec<u8>, value: &str) {
    for unit in value.encode_utf16().chain([0]) {
        word(out, unit);
    }
}

/// 枠のひな形のバイト列。
///
/// # 契約
/// - 後: 上の様式 (`context_help` でなければ DS_CONTEXTHELP を除く)・位置・部品の DLGTEMPLATE。部品は 4 バイトの境に置く (@test(sake_comctl32_core::sheet::template::tests::the_template_reads_back))
#[must_use]
pub fn frame(context_help: bool) -> Vec<u8> {
    written(if context_help { STYLE } else { STYLE & !DS_CONTEXTHELP }, FRAME, &ITEMS)
}

/// ウィザードの枠のひな形のバイト列。
///
/// # 契約
/// - 後: DS_CONTEXTHELP の無い様式と、タブ・線・戻る・次へ・完了・Cancel・ヘルプ・線の DLGTEMPLATE
///   (@test(sake::guests sheetwizard::the_default_host_matches_windows))
#[must_use]
pub fn wizard() -> Vec<u8> {
    written(STYLE & !DS_CONTEXTHELP, WIZARD_FRAME, &WIZARD_ITEMS)
}

/// 様式 `style`・位置 `place`・部品 `items` の DLGTEMPLATE。
fn written(style: u32, place: [u16; 4], items: &[Item]) -> Vec<u8> {
    let mut out = Vec::new();
    dword(&mut out, style);
    dword(&mut out, 0);
    word(&mut out, sake_num::Clamped::clamped(items.len()));
    for value in place {
        word(&mut out, value);
    }
    // メニュー・クラス・題名は無い。
    for value in [0; 3] {
        word(&mut out, value);
    }
    word(&mut out, POINTS);
    text(&mut out, FACE);
    for &item in items {
        while !out.len().is_multiple_of(4) {
            out.push(0);
        }
        dword(&mut out, item.style);
        dword(&mut out, 0);
        for value in item.place {
            word(&mut out, value);
        }
        word(&mut out, item.id);
        match item.class {
            Class::Number(number) => {
                word(&mut out, 0xFFFF);
                word(&mut out, number);
            }
            Class::Named(name) => text(&mut out, name),
        }
        text(&mut out, item.text);
        // 作成の追加のデータは無い。
        word(&mut out, 0);
    }
    out
}

/// タブのコントロールのひな形の長方形 (左・上・右・下、ダイアログの単位)。
pub const TAB_UNITS: [u32; 4] = [4, 4, 216, 118];
/// タブのコントロールの様式と番号。
pub const TAB_STYLE: u32 = 0x5003_0200;
/// タブのコントロールの番号。
pub const TAB_ID: u32 = 12320;

/// 呼び返しの後の枠のひな形 `bytes` から、最後のタブを除いたダイアログのひな形。タブは comctl32 が後から作る。
///
/// # 契約
/// - 拒む: 部品が [`frame`] と違うか、長さが違えば `None`
/// - 後: 部品の数を一つ減らし、タブの前で切ったもの (@test(sake_comctl32_core::sheet::template::tests::the_tab_is_cut))
#[must_use]
pub fn without_tab(bytes: &[u8]) -> Option<Vec<u8>> {
    let whole = frame(true);
    // 部品は見出し (様式・位置・空の 3 語・大きさ・書体) の後。
    let items = HEAD;
    let tab = tab_at(&whole)?;
    if bytes.len() != whole.len() || bytes.get(items..)? != whole.get(items..)? || bytes.get(COUNT_AT)? != whole.get(COUNT_AT)? {
        return None;
    }
    let mut cut = bytes.get(..tab)?.to_vec();
    *cut.get_mut(COUNT_AT)? = 4;
    Some(cut)
}

/// 見出しの長さ (様式 8、部品の数 2、位置と大きさ 8、メニュー・クラス・題名 6、書体の大きさ 2、書体の名前 26)。
const HEAD: usize = 52;
/// 部品の数の位置。
const COUNT_AT: usize = 8;

/// タブの部品の始まり (最後の部品の様式の位置)。
fn tab_at(whole: &[u8]) -> Option<usize> {
    whole.windows(4).rposition(|found| found == TAB_STYLE.to_le_bytes())
}

/// 呼び返しの後のウィザードの枠のひな形 `bytes`。部品は作るまで変わらない。
///
/// # 契約
/// - 拒む: 部品が [`wizard`] と違うか、長さが違えば `None`
/// - 後: 渡したもの (@test(sake::guests sheetwizard::the_default_host_matches_windows))
#[must_use]
pub fn kept(bytes: &[u8]) -> Option<Vec<u8>> {
    let whole = wizard();
    let same = bytes.len() == whole.len() && bytes.get(HEAD..)? == whole.get(HEAD..)? && bytes.get(COUNT_AT)? == whole.get(COUNT_AT)?;
    same.then(|| bytes.to_vec())
}

/// ページのひな形から外す様式: DS_FIXEDSYS・DS_MODALFRAME・WS_THICKFRAME・WS_SYSMENU・WS_CAPTION・WS_DISABLED・WS_VISIBLE・WS_POPUP。
const PAGE_REMOVED: u32 = 0x0000_0008 | 0x0000_0080 | 0x0004_0000 | 0x0008_0000 | 0x00C0_0000 | 0x0800_0000 | 0x1000_0000 | 0x8000_0000;

/// ページのひな形に足す様式: WS_CHILD・WS_TABSTOP・DS_CONTROL。
const PAGE_ADDED: u32 = 0x4000_0000 | 0x0001_0000 | 0x0000_0400;

/// comctl32 がページのひな形に書く様式 (guest/sheetres.golden の styled の四つと guest/sheetpage.golden のページ)。何度書いても同じ。
///
/// # 契約
/// - 後: 枠の様式を外して子の様式を足したもの (@test(sake_comctl32_core::sheet::template::tests::a_page_becomes_a_child) @test(sake::guests sheetpage::the_default_host_matches_windows) @test(sake::guests sheetres::the_default_host_matches_windows))
#[must_use]
pub const fn page_style(style: u32) -> u32 {
    style & !PAGE_REMOVED | PAGE_ADDED
}

/// WS_VISIBLE。
const WS_VISIBLE: u32 = 0x1000_0000;

/// モードレスのシートの枠のひな形の様式。WS_VISIBLE を外し、作った後に見せる。
///
/// # 契約
/// - 後: WS_VISIBLE だけを外した様式 @proptest(a_modeless_frame_is_shown_later)
#[must_use]
pub const fn hidden_style(style: u32) -> u32 {
    style & !WS_VISIBLE
}

/// ひな形の見出しを読むのに要る始めのバイト (DLGTEMPLATEEX の大きさの欄まで)。
pub const HEAD_PREFIX: usize = 26;

/// ひな形の欄の位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Head {
    /// 様式。
    pub style_at: u32,
    /// cx と cy。
    pub size_at: u32,
    /// メニュー (続けてクラスと題名)。
    pub menu_at: u32,
}

/// 始めの [`HEAD_PREFIX`] バイト `start` のひな形の欄の位置。DLGTEMPLATEEX は版 1 と印 0xFFFF で始まる。
///
/// # 契約
/// - 拒む: 4 バイトに満たなければ `None`
/// - 後: 形ごとの位置 (@test(sake_comctl32_core::sheet::template::tests::both_heads_are_told_apart))
#[must_use]
pub fn head(start: &[u8]) -> Option<Head> {
    let extended = start.get(..4)? == [1, 0, 0xFF, 0xFF];
    Some(if extended { Head { style_at: 12, size_at: 22, menu_at: 26 } } else { Head { style_at: 0, size_at: 14, menu_at: 18 } })
}

/// ひな形の写し `bytes` の様式をページの様式に書き換える。
///
/// # 契約
/// - 拒む: 見出しが無いか、様式の欄に満たなければ `None`
/// - 後: 様式の欄だけが [`page_style`] になる (@test(sake_comctl32_core::sheet::template::tests::only_the_style_is_rewritten))
pub fn restyle(bytes: &mut [u8]) -> Option<()> {
    let at = sake_num::host_len(head(bytes)?.style_at);
    let field = bytes.get_mut(at..)?.first_chunk_mut::<4>()?;
    *field = page_style(u32::from_le_bytes(*field)).to_le_bytes();
    Some(())
}

#[cfg(test)]
mod tests;
