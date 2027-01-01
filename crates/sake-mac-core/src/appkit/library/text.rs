//! `NSText` と `NSTextView` のメソッドの表。

use super::{Assembly, Method, Methods, methods};

/// `NSText` と `NSTextView` のメソッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextMethod {
    /// `-[NSText string]`
    String,
    /// `-[NSText drawsBackground]`
    DrawsBackground,
    /// `-[NSText setDrawsBackground:]`
    SetDrawsBackground,
    /// `-[NSText isEditable]`
    IsEditable,
    /// `-[NSText isSelectable]`
    IsSelectable,
    /// `-[NSTextView insertText:]`
    Insert,
}

/// `assembly` にメソッドの呼び口を置いて、`NSText`、`NSTextView` の表を返す。
pub(super) fn tables(assembly: &mut Assembly) -> [Methods; 2] {
    let mut ask = |method| assembly.ask(Method::Text(method));
    [
        methods([
            (b"string", ask(TextMethod::String)),
            (b"drawsBackground", ask(TextMethod::DrawsBackground)),
            (b"setDrawsBackground:", ask(TextMethod::SetDrawsBackground)),
            (b"isEditable", ask(TextMethod::IsEditable)),
            (b"isSelectable", ask(TextMethod::IsSelectable)),
        ]),
        methods([(b"insertText:", ask(TextMethod::Insert))]),
    ]
}
