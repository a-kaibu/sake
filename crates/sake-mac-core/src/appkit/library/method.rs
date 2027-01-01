//! AppKit のメソッドのホストの呼び出しの一覧。

use super::{MenuMethod, ScreenMethod, DecorMethod, ComboMethod, TabMethod, AlertMethod, Application, Array, ColorMethod, CenterMethod, NoteMethod, EventMethod, DateMethod, PanelMethod, FileMethod, Factory, FontMethod, Manager, Range, Sending, TimerMethod, View, Window, NibMethod};

/// AppKit のメソッドのホストの呼び出し。引数のレジスタはメソッドの呼び出しのまま (4 番目の RCX は R10 に移す)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    /// `NSApplication` のメソッド。
    Application(Application),
    /// 次に送るメッセージを聞く。
    Sending(Sending),
    /// `NSWindow` のメソッド。
    Window(Window),
    /// `NSView` と下のクラスのメソッド。
    View(View),
    /// `NSAlert` のメソッド。
    Alert(AlertMethod),
    /// `NSTabView` と `NSTabViewItem` のメソッド。
    Tab(TabMethod),
    /// `NSComboBox` のメソッド。
    Combo(ComboMethod),
    /// 見た目の持ち物のメソッド。
    Decor(DecorMethod),
    /// `NSMenu` と `NSMenuItem` のメソッド。
    Menu(MenuMethod),
    /// `NSArray` のメソッド。
    Array(Array),
    /// `NSScreen` のメソッド。
    Screen(ScreenMethod),
    /// `NSText` と `NSTextView`。
    Text(super::TextMethod),
    /// 部品を作るクラスのメソッド。
    Factory(Factory),
    /// `NSFont` のメソッド。
    Font(FontMethod),
    /// `NSFontManager` のメソッド。
    Manager(Manager),
    /// `NSColor` のメソッド。
    Color(ColorMethod),
    /// `NSSlider`・`NSProgressIndicator`・`NSLevelIndicator` の値のメソッド。
    Range(Range),
    /// `NSTimer` と `NSRunLoop` のメソッド。
    Timer(TimerMethod),
    /// イベントの取り出しと `NSEvent` のメソッド。
    Events(EventMethod),
    /// `NSDate` のクラスメソッド。
    Date(DateMethod),
    /// 色のパネルと窓の地の色。
    Panel(PanelMethod),
    /// パネルと道。
    Files(FileMethod),
    /// nib のメソッド。
    Nib(NibMethod),
    /// `NSNotificationCenter` のメソッド。
    Center(CenterMethod),
    /// `NSNotification` のメソッド。
    Note(NoteMethod),
}

mod all;
