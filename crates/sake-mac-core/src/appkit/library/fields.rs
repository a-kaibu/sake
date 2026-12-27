//! `NSControl` と `NSTextField` のメソッドの表。

use super::{Assembly, FieldSetting, Flag, Method, Methods, Setting, View, methods};

/// `assembly` にメソッドの呼び口を置いて、`NSControl`、`NSTextField` の表を返す。
pub(super) fn tables(assembly: &mut Assembly) -> [Methods; 2] {
    let control = methods([
        (b"stringValue", assembly.ask(Method::View(View::StringValue))),
        (b"setStringValue:", assembly.ask(Method::View(View::SetStringValue))),
        (b"isEnabled", assembly.ask(Method::View(View::Is(Flag::Enabled)))),
        (b"font", assembly.ask(Method::View(View::Font))),
    ]);
    let field = methods([
        (b"isEditable", assembly.ask(Method::View(View::Is(Flag::Editable)))),
        (b"isSelectable", assembly.ask(Method::View(View::Is(Flag::Selectable)))),
        (b"isBezeled", assembly.ask(Method::View(View::Is(Flag::Bezeled)))),
        (b"setBezeled:", assembly.ask(Method::View(View::Set(Setting::Field(FieldSetting::Bezeled))))),
        (b"setDrawsBackground:", assembly.ask(Method::View(View::Set(Setting::Field(FieldSetting::Background))))),
        (b"setEditable:", assembly.ask(Method::View(View::Set(Setting::Field(FieldSetting::Editable))))),
        (b"setSelectable:", assembly.ask(Method::View(View::Set(Setting::Field(FieldSetting::Selectable))))),
        (b"setFont:", assembly.ask(Method::View(View::Set(Setting::Field(FieldSetting::Font))))),
        (b"setTextColor:", assembly.ask(Method::View(View::Set(Setting::Field(FieldSetting::TextColor))))),
        (b"textColor", assembly.ask(Method::View(View::TextColor))),
    ]);
    [control, field]
}
