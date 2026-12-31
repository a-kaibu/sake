//! 色とフォントのパネルと、窓の地の色のメソッドの表。

use super::{Assembly, Method, Methods, methods};

/// `assembly` にメソッドの呼び口を置いた表。
pub(super) struct Tables {
    /// `NSWindow` に足すメソッド。
    pub(super) window: Methods,
    /// `NSColorPanel`
    pub(super) panel: Methods,
    /// `NSColorPanel` のクラスメソッド。
    pub(super) panel_class: Methods,
    /// `NSFontManager` に足すメソッド。
    pub(super) manager: Methods,
}

/// 表を作る。
pub(super) fn tables(assembly: &mut Assembly) -> Tables {
    // `-setSelectedFont:isMultiple:` の 4 番目の引数は RCX
    let set_selected = assembly.ask_with_fourth(Method::Panel(PanelMethod::SetSelectedFont));
    let mut ask = |method: PanelMethod| assembly.ask(Method::Panel(method));
    let window = methods([(b"backgroundColor", ask(PanelMethod::Background)), (b"setBackgroundColor:", ask(PanelMethod::SetBackground))]);
    let panel = methods([(b"color", ask(PanelMethod::Color)), (b"setColor:", ask(PanelMethod::SetColor))]);
    let panel_class = methods([(b"sharedColorPanel", ask(PanelMethod::Shared)), (b"sharedColorPanelExists", ask(PanelMethod::Exists))]);
    let manager = methods([
        (b"setSelectedFont:isMultiple:", set_selected),
        (b"selectedFont", ask(PanelMethod::SelectedFont)),
        (b"orderFrontFontPanel:", ask(PanelMethod::OrderFontPanel)),
        (b"convertFont:", ask(PanelMethod::ConvertFont)),
    ]);
    Tables { window, panel, panel_class, manager }
}

/// 色のパネルと窓の地の色のメソッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelMethod {
    /// `+[NSColorPanel sharedColorPanel]`
    Shared,
    /// `+[NSColorPanel sharedColorPanelExists]`
    Exists,
    /// `-[NSColorPanel color]`
    Color,
    /// `-[NSColorPanel setColor:]`
    SetColor,
    /// `-[NSWindow backgroundColor]`
    Background,
    /// `-[NSWindow setBackgroundColor:]`
    SetBackground,
    /// `-[NSFontManager setSelectedFont:isMultiple:]`
    SetSelectedFont,
    /// `-[NSFontManager selectedFont]`
    SelectedFont,
    /// `-[NSFontManager orderFrontFontPanel:]`
    OrderFontPanel,
    /// `-[NSFontManager convertFont:]`
    ConvertFont,
}
