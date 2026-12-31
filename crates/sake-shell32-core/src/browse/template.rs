//! 箱の DLGTEMPLATE (guest/shbrowse.golden)。子は説明の Static、状態の Static、OK、Cancel。木は WM_INITDIALOG で作る。

use super::Classic;

/// DS_CENTER・DS_SETFONT・DS_MODALFRAME を持つ、題名の欄とシステムメニューの箱。
const STYLE: u32 = 0x00C8_08C8;
/// 説明の Static と状態の Static の識別子。
pub const TITLE_ID: u16 = 0x3742;
/// 状態の Static の識別子。
pub const STATUS_ID: u16 = 0x3743;
/// 木の識別子。
pub const TREE_ID: u16 = 0x3741;
/// 見える子の Static。
const SHOWN_STATIC: u32 = 0x5002_0000;
/// 隠れた子の Static。
const HIDDEN_STATIC: u32 = 0x4002_0000;
/// 既定の押しボタン。
const DEFAULT_BUTTON: u32 = 0x5003_0001;
/// 押しボタン。
const PUSH_BUTTON: u32 = 0x5003_0000;
/// Static のクラスの番号。
const STATIC: u16 = 0x0082;
/// Button のクラスの番号。
const BUTTON: u16 = 0x0080;
/// 箱の大きさ (ダイアログの単位、クライアントは 318×306 画素)。
const SIZE: [u16; 2] = [212, 188];

/// 子の一つ。
struct Item<'a> {
    style: u32,
    /// ダイアログの単位の位置と大きさ。
    area: [u16; 4],
    id: u16,
    class: u16,
    text: &'a [u16],
}

fn put_words(out: &mut Vec<u8>, words: &[u16]) {
    for word in words {
        out.extend_from_slice(&word.to_le_bytes());
    }
}

fn put_text(out: &mut Vec<u8>, text: &[u16]) {
    put_words(out, text);
    put_words(out, &[0]);
}

fn put_item(out: &mut Vec<u8>, item: &Item<'_>) {
    while !out.len().is_multiple_of(4) {
        out.push(0);
    }
    out.extend_from_slice(&item.style.to_le_bytes());
    out.extend_from_slice(&0_u32.to_le_bytes());
    put_words(out, &item.area);
    put_words(out, &[item.id, 0xFFFF, item.class]);
    put_text(out, item.text);
    put_words(out, &[0]);
}

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// 指定 `box_` と説明 `title` の箱のテンプレート。
///
/// # 契約
/// - 後: 子は四つで、状態の Static は指定があれば見える @test(tests::the_template_holds_four_children)
#[must_use]
pub fn template(box_: Classic, title: &[u16]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&STYLE.to_le_bytes());
    out.extend_from_slice(&0_u32.to_le_bytes());
    put_words(&mut out, &[4, 0, 0]);
    put_words(&mut out, &SIZE);
    put_words(&mut out, &[0, 0]);
    put_text(&mut out, &units(box_.title()));
    put_words(&mut out, &[8]);
    put_text(&mut out, &units("MS Shell Dlg"));
    let status = if box_.status { SHOWN_STATIC } else { HIDDEN_STATIC };
    let (ok, cancel) = (units("OK"), units("Cancel"));
    let items = [
        Item { style: SHOWN_STATIC, area: [7, 7, 197, 20], id: TITLE_ID, class: STATIC, text: title },
        Item { style: status, area: [7, 27, 197, 12], id: STATUS_ID, class: STATIC, text: &[] },
        Item { style: DEFAULT_BUTTON, area: [100, 166, 50, 14], id: 1, class: BUTTON, text: &ok },
        Item { style: PUSH_BUTTON, area: [154, 166, 50, 14], id: 2, class: BUTTON, text: &cancel },
    ];
    for item in &items {
        put_item(&mut out, item);
    }
    out
}
