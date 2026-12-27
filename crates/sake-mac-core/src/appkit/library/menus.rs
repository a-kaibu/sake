//! `NSMenu`・`NSMenuItem` のメソッドと、アプリのメニューのメソッドの表。

use super::{Assembly, Method, Methods, Sending, methods};

/// メニューのメソッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuMethod {
    /// `-[NSMenu init]`
    Init,
    /// `-[NSMenu initWithTitle:]`
    InitTitled,
    /// `-[NSMenu title]`
    Title,
    /// `-[NSMenu addItem:]`
    Add,
    /// `-[NSMenu itemArray]`
    Items,
    /// `-[NSMenu numberOfItems]`
    Count,
    /// `-[NSMenu autoenablesItems]`
    Autoenables,
    /// `-[NSMenu update]`
    Update,
    /// `-[NSMenuItem init]`
    ItemInit,
    /// `-[NSMenuItem initWithTitle:action:keyEquivalent:]`
    ItemInitTitled,
    /// `+[NSMenuItem separatorItem]`
    Separator,
    /// `-[NSMenuItem title]`
    ItemTitle,
    /// `-[NSMenuItem keyEquivalent]`
    Key,
    /// `-[NSMenuItem keyEquivalentModifierMask]`
    Mask,
    /// `-[NSMenuItem setKeyEquivalentModifierMask:]`
    SetMask,
    /// `-[NSMenuItem setSubmenu:]`
    SetSubmenu,
    /// `-[NSMenuItem submenu]`
    Submenu,
    /// `-[NSMenuItem setTarget:]`
    SetTarget,
    /// `-[NSMenuItem target]`
    Target,
    /// `-[NSMenuItem isEnabled]`
    IsEnabled,
    /// `-[NSMenuItem isSeparatorItem]`
    IsSeparator,
    /// `-[NSMenuItem isHidden]`
    IsHidden,
    /// `-[NSApplication setMainMenu:]`
    SetMain,
    /// `-[NSApplication mainMenu]`
    Main,
    /// `-[NSApplication setServicesMenu:]`・`setWindowsMenu:`・`setHelpMenu:`
    Assign,
    /// `-[NSApplication orderFrontStandardAboutPanel:]`
    About,
}

/// クラスごとの表。
pub(super) struct Tables {
    pub(super) menu: Methods,
    pub(super) item: Methods,
    pub(super) item_class: Methods,
    pub(super) application: Methods,
}

/// `assembly` にメソッドの呼び口を置いて、表を返す。
pub(super) fn tables(assembly: &mut Assembly) -> Tables {
    let perform = assembly.once(Sending::PerformItem);
    let titled = assembly.ask_with_fourth(Method::Menu(MenuMethod::ItemInitTitled));
    let mut ask = |method: MenuMethod| assembly.ask(Method::Menu(method));
    let assign = ask(MenuMethod::Assign);
    Tables {
        menu: methods([
            (b"init", ask(MenuMethod::Init)),
            (b"initWithTitle:", ask(MenuMethod::InitTitled)),
            (b"title", ask(MenuMethod::Title)),
            (b"addItem:", ask(MenuMethod::Add)),
            (b"itemArray", ask(MenuMethod::Items)),
            (b"numberOfItems", ask(MenuMethod::Count)),
            (b"autoenablesItems", ask(MenuMethod::Autoenables)),
            (b"update", ask(MenuMethod::Update)),
            (b"performActionForItemAtIndex:", perform),
        ]),
        item: methods([
            (b"init", ask(MenuMethod::ItemInit)),
            (b"initWithTitle:action:keyEquivalent:", titled),
            (b"title", ask(MenuMethod::ItemTitle)),
            (b"keyEquivalent", ask(MenuMethod::Key)),
            (b"keyEquivalentModifierMask", ask(MenuMethod::Mask)),
            (b"setKeyEquivalentModifierMask:", ask(MenuMethod::SetMask)),
            (b"setSubmenu:", ask(MenuMethod::SetSubmenu)),
            (b"submenu", ask(MenuMethod::Submenu)),
            (b"setTarget:", ask(MenuMethod::SetTarget)),
            (b"target", ask(MenuMethod::Target)),
            (b"isEnabled", ask(MenuMethod::IsEnabled)),
            (b"isSeparatorItem", ask(MenuMethod::IsSeparator)),
            (b"isHidden", ask(MenuMethod::IsHidden)),
        ]),
        item_class: methods([(b"separatorItem", ask(MenuMethod::Separator))]),
        application: methods([
            (b"setMainMenu:", ask(MenuMethod::SetMain)),
            (b"mainMenu", ask(MenuMethod::Main)),
            (b"setServicesMenu:", assign),
            (b"setWindowsMenu:", assign),
            (b"setHelpMenu:", assign),
            (b"orderFrontStandardAboutPanel:", ask(MenuMethod::About)),
        ]),
    }
}
