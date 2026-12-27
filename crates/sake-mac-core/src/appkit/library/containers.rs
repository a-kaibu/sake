//! 中に部品を持つ部品 (`NSBox`・`NSScrollView`) のメソッドの表。

use super::{Assembly, Method, Methods, Setting, View, methods};

/// `assembly` にメソッドの呼び口を置いて、組の枠、巻き取る枠の表を返す。
pub(super) fn tables(assembly: &mut Assembly) -> [Methods; 2] {
    let titled = methods([(b"title", assembly.ask(Method::View(View::ButtonTitle))), (b"setTitle:", assembly.ask(Method::View(View::Set(Setting::Title))))]);
    let scroll = methods([(b"borderType", assembly.ask(Method::View(View::Border))), (b"setBorderType:", assembly.ask(Method::View(View::Set(Setting::Border))))]);
    [titled, scroll]
}
