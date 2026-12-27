//! `NSFont`・`NSFontManager`・`NSColor` のメソッドの表。

use super::{Assembly, ColorMethod, FontMethod, Manager, Method, Methods, methods};
use crate::appkit::fonts::Channel;

/// `assembly` にメソッドの呼び口を置いて、フォント、そのクラス、管理、そのクラス、色、そのクラスの表を返す。
pub(super) fn tables(assembly: &mut Assembly) -> [Methods; 6] {
    let font = methods([
        (b"fontName", assembly.ask(Method::Font(FontMethod::Name))),
        (b"familyName", assembly.ask(Method::Font(FontMethod::Family))),
        (b"pointSize", assembly.ask(Method::Font(FontMethod::Size))),
    ]);
    let font_class = methods([(b"fontWithName:size:", assembly.ask(Method::Font(FontMethod::Named)))]);
    let manager = methods([
        (b"convertFont:toHaveTrait:", assembly.ask_with_fourth(Method::Manager(Manager::Convert))),
        (b"traitsOfFont:", assembly.ask(Method::Manager(Manager::Traits))),
    ]);
    let manager_class = methods([(b"sharedFontManager", assembly.ask(Method::Manager(Manager::Shared)))]);
    let color = methods([
        (b"redComponent", assembly.ask(Method::Color(ColorMethod::Component(Channel::Red)))),
        (b"greenComponent", assembly.ask(Method::Color(ColorMethod::Component(Channel::Green)))),
        (b"blueComponent", assembly.ask(Method::Color(ColorMethod::Component(Channel::Blue)))),
        (b"alphaComponent", assembly.ask(Method::Color(ColorMethod::Component(Channel::Alpha)))),
    ]);
    let color_class = methods([(b"colorWithSRGBRed:green:blue:alpha:", assembly.ask(Method::Color(ColorMethod::Srgb))), (b"colorWithRed:green:blue:alpha:", assembly.ask(Method::Color(ColorMethod::Srgb)))]);

    [font, font_class, manager, manager_class, color, color_class]
}
