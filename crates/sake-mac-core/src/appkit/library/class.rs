//! ページに置くクラスと、その上のクラスとリンカの名前。

/// AppKit の頁にあるクラス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    /// `NSResponder`
    Responder,
    /// `NSApplication`
    Application,
    /// `NSNotification`
    Notification,
    /// `NSWindow`
    Window,
    /// `NSView`
    View,
    /// `NSControl`
    Control,
    /// `NSTextField`
    TextField,
    /// `NSText`
    Text,
    /// `NSTextView`
    TextView,
    /// `NSButton`
    Button,
    /// `NSFont`
    Font,
    /// `NSFontManager`
    FontManager,
    /// `NSColor`
    Color,
    /// `NSSwitch`
    Switch,
    /// `NSSlider`
    Slider,
    /// `NSProgressIndicator`
    ProgressIndicator,
    /// `NSLevelIndicator`
    LevelIndicator,
    /// `NSAlert`
    Alert,
    /// `NSBox`
    Box,
    /// `NSScrollView`
    ScrollView,
    /// `NSTabView`
    TabView,
    /// `NSTabViewItem`
    TabViewItem,
    /// `NSComboBox`
    ComboBox,
    /// `NSImageView`
    ImageView,
    /// `NSImage`
    Image,
    /// 部品の層 (`CALayer`)。取り込む名前は無い。
    Layer,
    /// `NSMenu`
    Menu,
    /// `NSMenuItem`
    MenuItem,
    /// `NSTimer` (Foundation)
    Timer,
    /// `NSRunLoop` (Foundation)
    RunLoop,
    /// `NSNotificationCenter` (Foundation)
    NotificationCenter,
    /// `NSEvent`
    Event,
    /// `NSDate` (Foundation)
    Date,
    /// `NSColorPanel`
    ColorPanel,
    /// `NSFontPanel`
    FontPanel,
    /// `NSSavePanel`
    SavePanel,
    /// `NSOpenPanel`
    OpenPanel,
    /// `NSURL` (Foundation)
    Url,
    /// `NSScreen`
    Screen,
    /// `NSPanel` (メソッドは無く、送ると名前を付けて止まる)
    Panel,
    /// `NSButtonCell` (メソッドは無く、送ると名前を付けて止まる)
    ButtonCell,
    /// `NSImageCell` (メソッドは無く、送ると名前を付けて止まる)
    ImageCell,
    /// `NSSegmentedCell` (メソッドは無く、送ると名前を付けて止まる)
    SegmentedCell,
    /// `NSTableCellView` (メソッドは無く、送ると名前を付けて止まる)
    TableCellView,
    /// `NSBezierPath` (メソッドは無く、送ると名前を付けて止まる)
    BezierPath,
    /// `NSBitmapImageRep` (メソッドは無く、送ると名前を付けて止まる)
    BitmapImageRep,
    /// `NSColorList` (メソッドは無く、送ると名前を付けて止まる)
    ColorList,
    /// `NSDocumentController` (メソッドは無く、送ると名前を付けて止まる)
    DocumentController,
    /// `NSPasteboard` (メソッドは無く、送ると名前を付けて止まる)
    Pasteboard,
    /// `NSToolbar` (メソッドは無く、送ると名前を付けて止まる)
    Toolbar,
    /// `NSToolbarItem` (メソッドは無く、送ると名前を付けて止まる)
    ToolbarItem,
    /// `NSWindowController` (メソッドは無く、送ると名前を付けて止まる)
    WindowController,
    /// `NSWorkspace` (メソッドは無く、送ると名前を付けて止まる)
    Workspace,
    /// `QLPreviewPanel` (メソッドは無く、送ると名前を付けて止まる)
    PreviewPanel,
}

impl Class {
    /// 全てのクラス (データの頁の順)。
    pub(super) const ALL: [Self; 54] = [Self::Responder, Self::Application, Self::Notification, Self::Window, Self::View, Self::Control, Self::TextField, Self::Button, Self::Font, Self::FontManager, Self::Color, Self::Switch, Self::Slider, Self::ProgressIndicator, Self::Timer, Self::RunLoop, Self::LevelIndicator, Self::Alert, Self::Box, Self::ScrollView, Self::TabView, Self::TabViewItem, Self::ComboBox, Self::ImageView, Self::Image, Self::Layer, Self::Menu, Self::MenuItem, Self::NotificationCenter, Self::Event, Self::Date, Self::ColorPanel, Self::FontPanel, Self::SavePanel, Self::OpenPanel, Self::Url, Self::Screen, Self::Text, Self::TextView, Self::Panel, Self::ButtonCell, Self::ImageCell, Self::SegmentedCell, Self::TableCellView, Self::BezierPath, Self::BitmapImageRep, Self::ColorList, Self::DocumentController, Self::Pasteboard, Self::Toolbar, Self::ToolbarItem, Self::WindowController, Self::Workspace, Self::PreviewPanel];

    pub(super) const fn name(self) -> &'static [u8] {
        match self {
            Self::Responder => b"NSResponder",
            Self::Application => b"NSApplication",
            Self::Notification => b"NSNotification",
            Self::Window => b"NSWindow",
            Self::View => b"NSView",
            Self::Control => b"NSControl",
            Self::TextField => b"NSTextField",
            Self::Text => b"NSText",
            Self::TextView => b"NSTextView",
            Self::Button => b"NSButton",
            Self::Font => b"NSFont",
            Self::FontManager => b"NSFontManager",
            Self::Color => b"NSColor",
            Self::Switch => b"NSSwitch",
            Self::Slider => b"NSSlider",
            Self::ProgressIndicator => b"NSProgressIndicator",
            Self::LevelIndicator => b"NSLevelIndicator",
            Self::Alert => b"NSAlert",
            Self::Box => b"NSBox",
            Self::ScrollView => b"NSScrollView",
            Self::TabView => b"NSTabView",
            Self::TabViewItem => b"NSTabViewItem",
            Self::ComboBox => b"NSComboBox",
            Self::ImageView => b"NSImageView",
            Self::Image => b"NSImage",
            Self::Layer => b"CALayer",
            Self::Menu => b"NSMenu",
            Self::MenuItem => b"NSMenuItem",
            Self::Timer => b"NSTimer",
            Self::RunLoop => b"NSRunLoop",
            Self::NotificationCenter => b"NSNotificationCenter",
            Self::Event => b"NSEvent",
            Self::Date => b"NSDate",
            Self::ColorPanel => b"NSColorPanel",
            Self::FontPanel => b"NSFontPanel",
            Self::SavePanel => b"NSSavePanel",
            Self::OpenPanel => b"NSOpenPanel",
            Self::Url => b"NSURL",
            Self::Screen => b"NSScreen",
            Self::Panel => b"NSPanel",
            Self::ButtonCell => b"NSButtonCell",
            Self::ImageCell => b"NSImageCell",
            Self::SegmentedCell => b"NSSegmentedCell",
            Self::TableCellView => b"NSTableCellView",
            Self::BezierPath => b"NSBezierPath",
            Self::BitmapImageRep => b"NSBitmapImageRep",
            Self::ColorList => b"NSColorList",
            Self::DocumentController => b"NSDocumentController",
            Self::Pasteboard => b"NSPasteboard",
            Self::Toolbar => b"NSToolbar",
            Self::ToolbarItem => b"NSToolbarItem",
            Self::WindowController => b"NSWindowController",
            Self::Workspace => b"NSWorkspace",
            Self::PreviewPanel => b"QLPreviewPanel",
        }
    }

    /// 上のクラス。`None` は `NSObject`。
    pub(super) const fn superclass(self) -> Option<Self> {
        match self {
            Self::Responder | Self::Notification | Self::Font | Self::FontManager | Self::Color | Self::Timer | Self::RunLoop | Self::Alert | Self::TabViewItem | Self::Image | Self::Layer | Self::Menu | Self::MenuItem | Self::NotificationCenter | Self::Event | Self::Date | Self::Url | Self::Screen | Self::ButtonCell | Self::ImageCell | Self::SegmentedCell | Self::BezierPath | Self::BitmapImageRep | Self::ColorList | Self::DocumentController | Self::Pasteboard | Self::Toolbar | Self::ToolbarItem | Self::Workspace => None,
            Self::Application | Self::Window | Self::View | Self::WindowController => Some(Self::Responder),
            Self::Control | Self::ProgressIndicator | Self::Box | Self::ScrollView | Self::TabView | Self::Text | Self::TableCellView => Some(Self::View),
            Self::TextView => Some(Self::Text),
            Self::ComboBox => Some(Self::TextField),
            Self::ColorPanel | Self::FontPanel | Self::SavePanel | Self::Panel => Some(Self::Window),
            Self::PreviewPanel => Some(Self::Panel),
            Self::OpenPanel => Some(Self::SavePanel),
            Self::TextField | Self::Button | Self::Switch | Self::Slider | Self::LevelIndicator | Self::ImageView => Some(Self::Control),
        }
    }

    /// 取り込めるクラスとメタクラスの名前。
    pub(super) const fn symbols(self) -> Option<[&'static [u8]; 2]> {
        match self {
            Self::Responder => Some([b"_OBJC_CLASS_$_NSResponder", b"_OBJC_METACLASS_$_NSResponder"]),
            Self::Application => Some([b"_OBJC_CLASS_$_NSApplication", b"_OBJC_METACLASS_$_NSApplication"]),
            Self::Window => Some([b"_OBJC_CLASS_$_NSWindow", b"_OBJC_METACLASS_$_NSWindow"]),
            Self::View => Some([b"_OBJC_CLASS_$_NSView", b"_OBJC_METACLASS_$_NSView"]),
            Self::Control => Some([b"_OBJC_CLASS_$_NSControl", b"_OBJC_METACLASS_$_NSControl"]),
            Self::TextField => Some([b"_OBJC_CLASS_$_NSTextField", b"_OBJC_METACLASS_$_NSTextField"]),
            Self::Text => Some([b"_OBJC_CLASS_$_NSText", b"_OBJC_METACLASS_$_NSText"]),
            Self::TextView => Some([b"_OBJC_CLASS_$_NSTextView", b"_OBJC_METACLASS_$_NSTextView"]),
            Self::Button => Some([b"_OBJC_CLASS_$_NSButton", b"_OBJC_METACLASS_$_NSButton"]),
            Self::Font => Some([b"_OBJC_CLASS_$_NSFont", b"_OBJC_METACLASS_$_NSFont"]),
            Self::FontManager => Some([b"_OBJC_CLASS_$_NSFontManager", b"_OBJC_METACLASS_$_NSFontManager"]),
            Self::Color => Some([b"_OBJC_CLASS_$_NSColor", b"_OBJC_METACLASS_$_NSColor"]),
            Self::Switch => Some([b"_OBJC_CLASS_$_NSSwitch", b"_OBJC_METACLASS_$_NSSwitch"]),
            Self::Slider => Some([b"_OBJC_CLASS_$_NSSlider", b"_OBJC_METACLASS_$_NSSlider"]),
            Self::ProgressIndicator => Some([b"_OBJC_CLASS_$_NSProgressIndicator", b"_OBJC_METACLASS_$_NSProgressIndicator"]),
            Self::LevelIndicator => Some([b"_OBJC_CLASS_$_NSLevelIndicator", b"_OBJC_METACLASS_$_NSLevelIndicator"]),
            Self::Timer => Some([b"_OBJC_CLASS_$_NSTimer", b"_OBJC_METACLASS_$_NSTimer"]),
            Self::RunLoop => Some([b"_OBJC_CLASS_$_NSRunLoop", b"_OBJC_METACLASS_$_NSRunLoop"]),
            Self::NotificationCenter => Some([b"_OBJC_CLASS_$_NSNotificationCenter", b"_OBJC_METACLASS_$_NSNotificationCenter"]),
            Self::Alert => Some([b"_OBJC_CLASS_$_NSAlert", b"_OBJC_METACLASS_$_NSAlert"]),
            Self::Box => Some([b"_OBJC_CLASS_$_NSBox", b"_OBJC_METACLASS_$_NSBox"]),
            Self::ScrollView => Some([b"_OBJC_CLASS_$_NSScrollView", b"_OBJC_METACLASS_$_NSScrollView"]),
            Self::TabView => Some([b"_OBJC_CLASS_$_NSTabView", b"_OBJC_METACLASS_$_NSTabView"]),
            Self::TabViewItem => Some([b"_OBJC_CLASS_$_NSTabViewItem", b"_OBJC_METACLASS_$_NSTabViewItem"]),
            Self::ComboBox => Some([b"_OBJC_CLASS_$_NSComboBox", b"_OBJC_METACLASS_$_NSComboBox"]),
            Self::ImageView => Some([b"_OBJC_CLASS_$_NSImageView", b"_OBJC_METACLASS_$_NSImageView"]),
            Self::Image => Some([b"_OBJC_CLASS_$_NSImage", b"_OBJC_METACLASS_$_NSImage"]),
            Self::Menu => Some([b"_OBJC_CLASS_$_NSMenu", b"_OBJC_METACLASS_$_NSMenu"]),
            Self::MenuItem => Some([b"_OBJC_CLASS_$_NSMenuItem", b"_OBJC_METACLASS_$_NSMenuItem"]),
            Self::Event => Some([b"_OBJC_CLASS_$_NSEvent", b"_OBJC_METACLASS_$_NSEvent"]),
            Self::Date => Some([b"_OBJC_CLASS_$_NSDate", b"_OBJC_METACLASS_$_NSDate"]),
            Self::ColorPanel => Some([b"_OBJC_CLASS_$_NSColorPanel", b"_OBJC_METACLASS_$_NSColorPanel"]),
            Self::SavePanel => Some([b"_OBJC_CLASS_$_NSSavePanel", b"_OBJC_METACLASS_$_NSSavePanel"]),
            Self::OpenPanel => Some([b"_OBJC_CLASS_$_NSOpenPanel", b"_OBJC_METACLASS_$_NSOpenPanel"]),
            Self::Url => Some([b"_OBJC_CLASS_$_NSURL", b"_OBJC_METACLASS_$_NSURL"]),
            Self::Screen => Some([b"_OBJC_CLASS_$_NSScreen", b"_OBJC_METACLASS_$_NSScreen"]),
            Self::Notification => Some([b"_OBJC_CLASS_$_NSNotification", b"_OBJC_METACLASS_$_NSNotification"]),
            Self::Panel => Some([b"_OBJC_CLASS_$_NSPanel", b"_OBJC_METACLASS_$_NSPanel"]),
            Self::ButtonCell => Some([b"_OBJC_CLASS_$_NSButtonCell", b"_OBJC_METACLASS_$_NSButtonCell"]),
            Self::ImageCell => Some([b"_OBJC_CLASS_$_NSImageCell", b"_OBJC_METACLASS_$_NSImageCell"]),
            Self::SegmentedCell => Some([b"_OBJC_CLASS_$_NSSegmentedCell", b"_OBJC_METACLASS_$_NSSegmentedCell"]),
            Self::TableCellView => Some([b"_OBJC_CLASS_$_NSTableCellView", b"_OBJC_METACLASS_$_NSTableCellView"]),
            Self::BezierPath => Some([b"_OBJC_CLASS_$_NSBezierPath", b"_OBJC_METACLASS_$_NSBezierPath"]),
            Self::BitmapImageRep => Some([b"_OBJC_CLASS_$_NSBitmapImageRep", b"_OBJC_METACLASS_$_NSBitmapImageRep"]),
            Self::ColorList => Some([b"_OBJC_CLASS_$_NSColorList", b"_OBJC_METACLASS_$_NSColorList"]),
            Self::DocumentController => Some([b"_OBJC_CLASS_$_NSDocumentController", b"_OBJC_METACLASS_$_NSDocumentController"]),
            Self::Pasteboard => Some([b"_OBJC_CLASS_$_NSPasteboard", b"_OBJC_METACLASS_$_NSPasteboard"]),
            Self::Toolbar => Some([b"_OBJC_CLASS_$_NSToolbar", b"_OBJC_METACLASS_$_NSToolbar"]),
            Self::ToolbarItem => Some([b"_OBJC_CLASS_$_NSToolbarItem", b"_OBJC_METACLASS_$_NSToolbarItem"]),
            Self::WindowController => Some([b"_OBJC_CLASS_$_NSWindowController", b"_OBJC_METACLASS_$_NSWindowController"]),
            Self::Workspace => Some([b"_OBJC_CLASS_$_NSWorkspace", b"_OBJC_METACLASS_$_NSWorkspace"]),
            Self::PreviewPanel => Some([b"_OBJC_CLASS_$_QLPreviewPanel", b"_OBJC_METACLASS_$_QLPreviewPanel"]),
            Self::Layer | Self::FontPanel => None,
        }
    }
}
