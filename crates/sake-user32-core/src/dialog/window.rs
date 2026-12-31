//! テンプレートから作るダイアログの様式と、子のダイアログの長方形。

#[cfg(test)]
mod tests;

use sake_geom::{Point, Rect, Size};

use crate::insets::placed;
use crate::restyle::WS_EX_WINDOWEDGE;
use crate::styles::{WS_CLIPSIBLINGS, WS_VISIBLE};
use crate::template::{DS_SETFONT, Styles};

/// DS_ABSALIGN: 位置を画面の左上から測る。
pub const DS_ABSALIGN: u32 = 0x0001;
/// DS_3DLOOK。
const DS_3DLOOK: u32 = 0x0004;
/// DS_FIXEDSYS (DS_SETFONT と一緒に DS_SHELLFONT)。
const DS_FIXEDSYS: u32 = 0x0008;
/// DS_MODALFRAME。
const DS_MODALFRAME: u32 = 0x0080;
/// DS_CENTER。
pub const DS_CENTER: u32 = 0x0800;
/// DS_CONTEXTHELP (DS_MODALFRAME と一緒のものを測った。WS_EX_CONTEXTHELP を足す)。
const DS_CONTEXTHELP: u32 = 0x2000;
/// DS_SETFOREGROUND (guest/toolframe.golden: 隠れたモードレスのダイアログの作成は、有無で変わらない)。
const DS_SETFOREGROUND: u32 = 0x0200;
/// WS_EX_TOOLWINDOW (guest/toolframe.golden: 枠とメッセージは変わらない)。
const WS_EX_TOOLWINDOW: u32 = 0x0080;
/// 測ったダイアログの様式。
const DS_MEASURED: u32 = DS_3DLOOK | DS_FIXEDSYS | DS_SETFONT | DS_MODALFRAME | DS_CENTER | DS_CONTEXTHELP | DS_ABSALIGN | DS_SETFOREGROUND;
/// WS_EX_DLGMODALFRAME。
pub const WS_EX_DLGMODALFRAME: u32 = 0x0001;
/// WS_EX_CONTEXTHELP。
const WS_EX_CONTEXTHELP: u32 = 0x0400;
/// WS_EX_CONTROLPARENT。
const WS_EX_CONTROLPARENT: u32 = 0x0001_0000;
/// 題名の欄とシステムメニューのあるポップアップ。
const MENU_POPUP: u32 = 0x80C8_0000;
/// 細い枠のポップアップ。
const THIN_POPUP: u32 = 0x8040_0000;

/// テンプレートの様式が、測った組か。
///
/// # 契約
/// - 後: 下の語が測った印だけで、拡張の様式が 0 か WS_EX_TOOLWINDOW で、DS_CONTEXTHELP が DS_MODALFRAME なしに立っていなければ真 @test(only_measured_styles_are_accepted)
#[must_use]
pub const fn measured(Styles { style, ex_style }: Styles) -> bool {
    let lone_help = style & DS_CONTEXTHELP != 0 && style & DS_MODALFRAME == 0;
    style & 0xFFFF & !DS_MEASURED == 0 && !lone_help && ex_style & !WS_EX_TOOLWINDOW == 0
}

/// テンプレートの様式 `style` の、枠を決める上の語。
///
/// # 契約
/// - 後: WS_VISIBLE を外して WS_CLIPSIBLINGS を足した上の語 @test(the_frame_bits_are_the_upper_word)
#[must_use]
pub const fn frame_bits(style: u32) -> u32 {
    (style & 0xFFFF_0000 & !WS_VISIBLE) | WS_CLIPSIBLINGS
}

/// 枠の様式を作り替えない形 (測った二つのポップアップ) なら、その拡張の様式。
///
/// # 契約
/// - 後: WS_CLIPSIBLINGS を除いて二つのポップアップのどれかなら WS_EX_WINDOWEDGE @test(the_frame_bits_are_the_upper_word) @test(sake::guests dialog::the_default_host_matches_windows)
#[must_use]
pub const fn kept_frame(frame_bits: u32) -> Option<u32> {
    let bare = frame_bits & !WS_CLIPSIBLINGS;
    if bare == MENU_POPUP || bare == THIN_POPUP { Some(WS_EX_WINDOWEDGE) } else { None }
}

/// 作るダイアログの様式と拡張の様式。`frame` は枠の様式、`template` はテンプレートの様式と拡張の様式。
///
/// # 契約
/// - 後: 枠の様式にテンプレートの下の語と DS_3DLOOK を足し、拡張の様式は枠の拡張にテンプレートの WS_EX_TOOLWINDOW と WS_EX_CONTROLPARENT と、DS_MODALFRAME・DS_CONTEXTHELP の分を足す @test(a_dialog_keeps_the_template_bits) @test(sake::guests dialog::the_default_host_matches_windows) @test(sake::guests dlghelp::the_default_host_matches_windows)
#[must_use]
pub const fn created(frame: Styles, template: TemplateStyle) -> Styles {
    let TemplateStyle(Styles { style: template, ex_style: asked }) = template;
    let mut ex_style = frame.ex_style | (asked & WS_EX_TOOLWINDOW) | WS_EX_CONTROLPARENT;
    if template & DS_MODALFRAME != 0 {
        ex_style |= WS_EX_DLGMODALFRAME;
    }
    if template & DS_CONTEXTHELP != 0 {
        ex_style |= WS_EX_CONTEXTHELP;
    }
    Styles { style: frame.style | (template & 0xFFFF) | DS_3DLOOK, ex_style }
}

/// テンプレートに書いた様式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TemplateStyle(pub Styles);

/// 子のダイアログの測ったテンプレートの様式: DS_SETFONT と DS_CONTROL と WS_CHILD。
const CHILD_STYLE: u32 = 0x4000_0440;
/// 子のテンプレートにあってもよい様式: WS_VISIBLE、作ったダイアログが持つ DS_3DLOOK、WS_TABSTOP (comctl32 がページのテンプレートに
/// 足す。guest/sheetpage.golden)。
const CHILD_OPTIONAL: u32 = WS_VISIBLE | DS_3DLOOK | 0x0001_0000;

/// テンプレートの様式 `template` が、測った子のダイアログのものか。
///
/// # 契約
/// - 後: WS_VISIBLE・DS_3DLOOK・WS_TABSTOP を除くと DS_SETFONT・DS_CONTROL・WS_CHILD だけ @test(a_child_template_is_the_measured_one) @test(sake::guests dlgtemplatechild::the_default_host_matches_windows)
#[must_use]
pub const fn child_template(TemplateStyle(Styles { style: template, .. }): TemplateStyle) -> bool {
    template & !CHILD_OPTIONAL == CHILD_STYLE
}

/// 子のダイアログを作る様式: テンプレートの様式から WS_VISIBLE を外し、DS_3DLOOK を足す。
///
/// # 契約
/// - 後: WS_VISIBLE を持たず DS_3DLOOK を持ち、他の印はテンプレートのまま @test(a_child_template_is_the_measured_one) @test(sake::guests dlgtemplatechild::the_default_host_matches_windows)
#[must_use]
pub const fn child_style(TemplateStyle(Styles { style: template, .. }): TemplateStyle) -> u32 {
    (template & !WS_VISIBLE) | DS_3DLOOK
}

/// 子のダイアログの長方形。`pixels` は親のクライアントの左上 `origin` から測った [x, y, 幅, 高さ]。
///
/// # 契約
/// - 後: 左上は `origin` に x と y を足し、大きさは幅と高さ。あふれは端で止める @test(a_child_box_moves_with_the_client) @test(sake::guests dlgtemplatechild::the_default_host_matches_windows)
#[must_use]
pub const fn child_box(origin: Point<i32>, pixels: [i32; 4]) -> Rect<i32> {
    let [x, y, width, height] = pixels;
    placed(Point { x: origin.x.saturating_add(x), y: origin.y.saturating_add(y) }, Size { width, height })
}
