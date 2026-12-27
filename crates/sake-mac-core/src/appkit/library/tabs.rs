//! `NSTabView` と `NSTabViewItem` のメソッドと、その表。

use super::{Assembly, Method, Methods, methods};

/// `NSTabView` と `NSTabViewItem` のメソッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabMethod {
    /// `-insertTabViewItem:atIndex:`
    Insert,
    /// `-addTabViewItem:`
    Add,
    /// `-numberOfTabViewItems`
    Count,
    /// `-selectedTabViewItem`
    Selected,
    /// `-indexOfTabViewItem:`
    IndexOf,
    /// `-selectTabViewItemAtIndex:`
    Select,
    /// `-label`
    Label,
    /// `-setLabel:`
    SetLabel,
    /// `-view`
    View,
    /// `-tabState`
    State,
}

/// `assembly` にメソッドの呼び口を置いて、タブ、項目の表を返す。
pub(super) fn tables(assembly: &mut Assembly) -> [Methods; 2] {
    let insert = assembly.ask_with_fourth(Method::Tab(TabMethod::Insert));
    let mut ask = |method: TabMethod| assembly.ask(Method::Tab(method));
    let mut view = methods([
        (b"addTabViewItem:", ask(TabMethod::Add)),
        (b"numberOfTabViewItems", ask(TabMethod::Count)),
        (b"selectedTabViewItem", ask(TabMethod::Selected)),
        (b"indexOfTabViewItem:", ask(TabMethod::IndexOf)),
        (b"selectTabViewItemAtIndex:", ask(TabMethod::Select)),
    ]);
    view.extend(methods([(b"insertTabViewItem:atIndex:", insert)]));
    let item = methods([(b"label", ask(TabMethod::Label)), (b"setLabel:", ask(TabMethod::SetLabel)), (b"view", ask(TabMethod::View)), (b"tabState", ask(TabMethod::State))]);
    [view, item]
}
