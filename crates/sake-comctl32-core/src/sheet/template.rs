//! プロパティシートの枠のダイアログのひな形 (DLGTEMPLATE)。PSCB_PRECREATE の呼び返しへ、書き換えられる形で渡すもの。
//!
//! Windows 実機 (guest/sheet.h の template、en-US): 様式 0x90C820C4、位置 (20, 20)、大きさ 220x140、題名は空、"MS Shell Dlg" の
//! 8 ポイント。部品は OK・Cancel・&Apply・Help の押しボタンと、タブのコントロール。

/// 枠の様式。
const STYLE: u32 = 0x90C8_20C4;
/// 枠の位置と大きさ (ダイアログの単位)。
const FRAME: [u16; 4] = [20, 20, 220, 140];
/// 書体の大きさ (ポイント)。
const POINTS: u16 = 8;
/// 書体の名前。
const FACE: &str = "MS Shell Dlg";
/// 押しボタンのクラスの番号 (0xFFFF の後の語)。
const BUTTON_CLASS: u16 = 0x0080;

/// 部品のクラス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Class {
    /// 番号の押しボタン。
    Button,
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
    Item { style, place: [x, 122, 50, 14], id, class: Class::Button, text }
}

/// ひな形の部品 (並びはそのまま作る順)。
const ITEMS: [Item; 5] = [
    button(0x5003_0001, 4, 1, "OK"),
    button(0x5001_0000, 58, 2, "Cancel"),
    button(0x5801_0000, 112, 12321, "&Apply"),
    button(0x5003_0000, 166, 9, "Help"),
    Item { style: 0x5003_0200, place: [4, 4, 212, 114], id: 12320, class: Class::Named("SysTabControl32"), text: "" },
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
/// - 後: 上の様式・位置・部品の DLGTEMPLATE。部品は 4 バイトの境に置く (@test(sake_comctl32_core::sheet::template::tests::the_template_reads_back))
#[must_use]
pub fn frame() -> Vec<u8> {
    let mut out = Vec::new();
    dword(&mut out, STYLE);
    dword(&mut out, 0);
    word(&mut out, 5);
    for value in FRAME {
        word(&mut out, value);
    }
    // メニュー・クラス・題名は無い。
    for value in [0; 3] {
        word(&mut out, value);
    }
    word(&mut out, POINTS);
    text(&mut out, FACE);
    for item in ITEMS {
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
            Class::Button => {
                word(&mut out, 0xFFFF);
                word(&mut out, BUTTON_CLASS);
            }
            Class::Named(name) => text(&mut out, name),
        }
        text(&mut out, item.text);
        // 作成の追加のデータは無い。
        word(&mut out, 0);
    }
    out
}

#[cfg(test)]
mod tests;
