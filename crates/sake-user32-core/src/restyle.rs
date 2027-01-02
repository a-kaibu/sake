//! SetWindowLong の様式 (GWL_STYLE) と拡張様式 (GWL_EXSTYLE) の書き換えの規則。

#[cfg(test)]
mod tests;

use crate::styles::{WS_CAPTION, WS_VISIBLE};
use crate::template::Styles;
use crate::winframe::WS_EX_LAYERED;

/// WS_CHILD。
pub const WS_CHILD: u32 = 0x4000_0000;
/// WS_POPUP。
pub const WS_POPUP: u32 = 0x8000_0000;
/// WS_CLIPSIBLINGS。
pub const WS_CLIPSIBLINGS: u32 = 0x0400_0000;
/// WS_SYSMENU。
const WS_SYSMENU: u32 = 0x0008_0000;
/// WS_MINIMIZEBOX。
const WS_MINIMIZEBOX: u32 = 0x0002_0000;
/// WS_MAXIMIZEBOX。
const WS_MAXIMIZEBOX: u32 = 0x0001_0000;
/// WS_EX_TOPMOST。
pub const WS_EX_TOPMOST: u32 = 0x0000_0008;
/// WS_EX_ACCEPTFILES。
pub const WS_EX_ACCEPTFILES: u32 = 0x0000_0010;
/// WS_EX_TOOLWINDOW。
const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
/// WS_EX_CONTROLPARENT。
const WS_EX_CONTROLPARENT: u32 = 0x0001_0000;
/// WS_EX_CLIENTEDGE。
const WS_EX_CLIENTEDGE: u32 = 0x0000_0200;
/// WS_EX_WINDOWEDGE。
pub const WS_EX_WINDOWEDGE: u32 = 0x0000_0100;
/// 題名の欄のあるポップアップから、枠を全て除くときに外れる様式。
const POPUP_FRAME: u32 = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX;

/// 拡張様式 `ex_style` の、最前面にする (`front`) か最前面をやめるときの値。
///
/// # 契約
/// - 後: WS_EX_TOPMOST だけを `front` に合わせる @test(sake_user32_core::restyle::tests::stacking_changes_only_the_topmost_bit)
#[must_use]
pub const fn stacked_ex_style(ex_style: u32, front: bool) -> u32 {
    if front { ex_style | WS_EX_TOPMOST } else { ex_style & !WS_EX_TOPMOST }
}

/// 重なるウィンドウへの様式 `value` の書き込みの後の様式。重なるウィンドウは WS_CLIPSIBLINGS を外せない (guest/dxutwin.golden の
/// restyle: 0x00CA0000 を書くと 0x04CA0000 のまま)。
///
/// # 契約
/// - 後: 子なら `value`、他は WS_CLIPSIBLINGS を足した様式 @test(overlapped_windows_keep_clipping_siblings) @kani(user_kept_style)
#[must_use]
pub const fn kept_style(value: u32, child: bool) -> u32 {
    if child { value } else { value | WS_CLIPSIBLINGS }
}

/// GWL_STYLE の書き換えのうち、様式のビットの他に起きること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StyleRewrite {
    /// 様式のビットだけが替わる。
    Bits,
    /// WS_VISIBLE が外れて隠れる。活性化も Z 順の知らせも送らず、活性とフォーカスは残る (Windows 実機 guest/restyle.golden)。
    Hide,
    /// 様式のビットを替えた後に、隠れた親の中の子を見せる。
    Show,
}

/// 書き換えるウィンドウの家族の位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tie {
    /// 持ち主のある最上位のウィンドウ。
    Owned,
    /// 隠れた親の中の子。
    UnseenChild,
    /// 他。
    Other,
}

/// 様式の書き換えの前と後。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    /// 今の値。
    pub old: u32,
    /// 書く値。
    pub new: u32,
}

/// 書き換えるウィンドウの様子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Standing {
    /// 見えるか。
    pub visible: bool,
    /// メニューがあるか。
    pub menu: bool,
    /// 子があるか。
    pub children: bool,
    /// 家族の位置。
    pub tie: Tie,
}

/// GWL_STYLE の書き換えで起きること。
///
/// 書けると測った様式は次の通り。今と同じ様式か、見える ([`Standing::visible`])、題名の欄とメニュー ([`Standing::menu`]) の
/// あるウィンドウの WS_POPUP だけを替えた様式 (guest/sdlwindow.golden の setstyle、guest/fullwin.golden の style・plain) はビットだけ、
/// 見える、題名の欄がありメニューも子も無い ([`Standing::children`] が偽)、親の無いウィンドウの WS_VISIBLE だけを外した様式 (guest/restyle.golden) は隠す。
/// 隠れた、題名の欄とメニューのあるポップアップから枠 (題名の欄の枠と最大化のボタン) を全て除いた様式 (体験版 4025。
/// guest/fullpop.golden の style) もビットだけ。
/// 隠れた、持ち主のある、メニューの無い、題名の欄のあるポップアップを WS_CHILD だけの様式にするのもビットだけ、隠れた親の中の隠れた子に
/// WS_VISIBLE を足すのは見せる (guest/restylechild.golden)。
///
/// # 契約
/// - 拒む: 他の変化は `None` @test(only_measured_rewrites_are_taken) @kani(user_style_rewrite)
/// - 後: 同じ様式と WS_POPUP の変化と枠を全て除く変化とポップアップを子の様式にする変化は `Bits`、WS_VISIBLE を外す変化は `Hide`、隠れた親の中の子に WS_VISIBLE を足す変化は `Show` @test(sake::guests restylechild::the_default_host_matches_windows) @kani(user_style_rewrite)
#[must_use]
pub const fn style_rewrite(Change { old, new }: Change, Standing { visible, menu, children, tie }: Standing) -> Option<StyleRewrite> {
    let captioned = old & WS_CAPTION == WS_CAPTION && old & WS_CHILD == 0;
    let bared = !visible && old & WS_POPUP != 0 && old & !new == POPUP_FRAME && new & !old == 0;
    let adopted = !visible && !menu && captioned && matches!(tie, Tie::Owned) && old & WS_POPUP != 0 && new == WS_CHILD | WS_CLIPSIBLINGS;
    let shown = !visible && !menu && matches!(tie, Tie::UnseenChild) && old == WS_CHILD | WS_CLIPSIBLINGS && new == WS_CHILD | WS_VISIBLE;
    if old == new || adopted || (captioned && menu && (bared || (visible && old ^ new == WS_POPUP))) {
        Some(StyleRewrite::Bits)
    } else if shown {
        Some(StyleRewrite::Show)
    } else if old ^ new == WS_VISIBLE && visible && captioned && !menu && !children {
        Some(StyleRewrite::Hide)
    } else {
        None
    }
}

/// 様式を `style` に替えた後の拡張の様式: 題名の欄が無くなれば WS_EX_WINDOWEDGE も無くなる。
///
/// # 契約
/// - 後: 題名の欄があればそのまま、無ければ WS_EX_WINDOWEDGE だけを除いたもの @test(a_window_without_a_caption_loses_its_edge) @kani(user_style_rewrite) @test(sake::guests fullpop::the_default_host_matches_windows)
#[must_use]
pub const fn edge_kept(Styles { style, ex_style }: Styles) -> u32 {
    if style & WS_CAPTION == WS_CAPTION { ex_style } else { ex_style & !WS_EX_WINDOWEDGE }
}

/// 書き換えた後の拡張様式 ([`ex_style_rewrite`])。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExStyles {
    /// WM_STYLECHANGED の STYLESTRUCT の後の様式。
    pub told: u32,
    /// ウィンドウの拡張様式。
    pub stored: u32,
}

/// 隠れた親の中の、棒の無い子の WS_EX_CLIENTEDGE の付け外し (付け外しの無い書き換えも含む)。渡した値のまま変わる
/// (guest/exedge.golden)。
///
/// # 契約
/// - 拒む: WS_EX_CLIENTEDGE の他が変わる形は `None` @test(an_edge_rewrite_keeps_other_bits)
/// - 後: 知らせる拡張様式もウィンドウの拡張様式も渡した値 @test(sake::guests exedge::the_default_host_matches_windows)
#[must_use]
pub const fn edge_rewrite(Change { old, new }: Change) -> Option<ExStyles> {
    if (old ^ new) & !WS_EX_CLIENTEDGE == 0 { Some(ExStyles { told: new, stored: new }) } else { None }
}

/// 隠れた子の様式のウィンドウ (様式 `style`) から WS_EX_CONTROLPARENT と WS_EX_TOOLWINDOW を一緒に外す書き換え。渡した値のまま変わる
/// (guest/restylechild.golden の plain)。
///
/// # 契約
/// - 拒む: 子の様式でないか見えるか、二つを一緒に外すほかの変化は `None` @test(a_hidden_child_drops_the_tool_bits)
/// - 後: 知らせる拡張様式もウィンドウの拡張様式も渡した値 @test(sake::guests restylechild::the_default_host_matches_windows)
#[must_use]
pub const fn child_rewrite(Change { old, new }: Change, style: u32) -> Option<ExStyles> {
    let tool = WS_EX_CONTROLPARENT | WS_EX_TOOLWINDOW;
    let hidden = style & (WS_CHILD | WS_VISIBLE) == WS_CHILD;
    if hidden && old ^ new == tool && new & tool == 0 { Some(ExStyles { told: new, stored: new }) } else { None }
}

/// GWL_EXSTYLE の書き換えの答え。
///
/// SetWindowLongA の GWL_EXSTYLE に渡した拡張様式 [`Change::new`] で変わった後の、WM_STYLECHANGED が知らせる拡張様式と、ウィンドウの拡張様式。
/// WS_EX_TOPMOST は SetWindowPos でしか変わらないので、今の拡張様式 ([`Change::old`]) に足しても変わらない (Windows 実機 guest/fullwin.golden の
/// exstyle)。WS_EX_WINDOWEDGE は外しても残り、知らせるのは外した値 (guest/oncecapstyle.golden の second の前の様式)。
///
/// # 契約
/// - 拒む: 今と同じ拡張様式 (guest/ownedform.golden の exstyle) か、WS_EX_ACCEPTFILES か WS_EX_LAYERED を替えるか WS_EX_WINDOWEDGE を外す形か、最前面でないウィンドウの今の拡張様式に WS_EX_TOPMOST を足す形の他 (測っていない) は `None` @test(extended_styles_change_only_accepted_bits) @kani(user_ex_style_rewrite)
/// - 後: 上の二つの拡張様式 @test(sake::guests oncecapstyle::the_default_host_matches_windows) @test(sake::guests fullwin::the_default_host_matches_windows)
#[must_use]
pub const fn ex_style_rewrite(Change { old, new }: Change) -> Option<ExStyles> {
    let edge = old & WS_EX_WINDOWEDGE;
    if old & WS_EX_TOPMOST == 0 && new == old | WS_EX_TOPMOST {
        Some(ExStyles { told: old, stored: old })
    } else if (old ^ (new | edge)) & !(WS_EX_ACCEPTFILES | WS_EX_LAYERED) == 0 {
        Some(ExStyles { told: new, stored: new | edge })
    } else {
        None
    }
}
