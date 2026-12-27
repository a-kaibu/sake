//! `NSButton`・`NSSwitch` のメソッドと、文字の欄とボタンを作るクラスのメソッドの表。

use super::{Assembly, ButtonSetting, Factory, Method, Methods, Sending, Setting, View, methods};

/// `assembly` にメソッドの呼び口を置いて、ボタン、スイッチ、欄を作るクラス、ボタンを作るクラスの表を返す。
pub(super) fn tables(assembly: &mut Assembly) -> [Methods; 4] {
    let title = assembly.ask(Method::View(View::ButtonTitle));
    let click = assembly.once(Sending::PerformClick);
    let button = methods([
        (b"title", title),
        (b"performClick:", click),
        (b"setTitle:", assembly.ask(Method::View(View::Set(Setting::Title)))),
        (b"setBezelStyle:", assembly.ask(Method::View(View::Set(Setting::Button(ButtonSetting::Bezel))))),
        (b"setTarget:", assembly.ask(Method::View(View::Set(Setting::Button(ButtonSetting::Target))))),
        (b"setAction:", assembly.ask(Method::View(View::Set(Setting::Button(ButtonSetting::Action))))),
        (b"setState:", assembly.ask(Method::View(View::Set(Setting::Button(ButtonSetting::State))))),
        (b"setAllowsMixedState:", assembly.ask(Method::View(View::Set(Setting::Button(ButtonSetting::Mixed))))),
        (b"setButtonType:", assembly.ask(Method::View(View::Set(Setting::Button(ButtonSetting::Type))))),
        (b"state", assembly.ask(Method::View(View::State))),
        (b"allowsMixedState", assembly.ask(Method::View(View::AllowsMixed))),
    ]);
    let switch = methods([
        (b"performClick:", click),
        (b"setTarget:", assembly.ask(Method::View(View::Set(Setting::Button(ButtonSetting::Target))))),
        (b"setAction:", assembly.ask(Method::View(View::Set(Setting::Button(ButtonSetting::Action))))),
        (b"setState:", assembly.ask(Method::View(View::Set(Setting::Button(ButtonSetting::State))))),
        (b"state", assembly.ask(Method::View(View::State))),
    ]);
    let label = methods([(b"labelWithString:", assembly.ask(Method::Factory(Factory::Label)))]);
    let made = assembly.ask_with_fourth(Method::Factory(Factory::Button));
    let pushed = methods([(b"buttonWithTitle:target:action:", made)]);
    [button, switch, label, pushed]
}
