//! `NSComboBox` のメソッドと、その表。欄の文字と打てるかは `NSTextField` のメソッドを引き継ぐ。

use super::{Assembly, ButtonSetting, Method, Methods, Setting, View, methods};

/// `NSComboBox` のメソッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComboMethod {
    /// `-addItemWithObjectValue:`
    Add,
    /// `-numberOfItems`
    Count,
    /// `-selectItemAtIndex:`
    Select,
    /// `-indexOfSelectedItem`
    Index,
    /// `-objectValueOfSelectedItem`
    Value,
}

/// `assembly` にメソッドの呼び口を置いて、表を返す。
pub(super) fn table(assembly: &mut Assembly) -> Methods {
    let mut ask = |method: ComboMethod| assembly.ask(Method::Combo(method));
    let mut own = methods([
        (b"addItemWithObjectValue:", ask(ComboMethod::Add)),
        (b"numberOfItems", ask(ComboMethod::Count)),
        (b"selectItemAtIndex:", ask(ComboMethod::Select)),
        (b"indexOfSelectedItem", ask(ComboMethod::Index)),
        (b"objectValueOfSelectedItem", ask(ComboMethod::Value)),
    ]);
    own.extend(methods([
        (b"setTarget:", assembly.ask(Method::View(View::Set(Setting::Button(ButtonSetting::Target))))),
        (b"setAction:", assembly.ask(Method::View(View::Set(Setting::Button(ButtonSetting::Action))))),
    ]));
    own
}
