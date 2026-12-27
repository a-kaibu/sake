//! `Method` の下の、クラスごとのメソッドの種類。

use crate::appkit::fonts::Channel;
/// `NSTimer` と `NSRunLoop` のメソッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimerMethod {
    /// `+timerWithTimeInterval:target:selector:userInfo:repeats:`
    Make,
    /// `+scheduledTimerWithTimeInterval:target:selector:userInfo:repeats:`
    Schedule,
    /// `-isValid`
    IsValid,
    /// `-timeInterval`
    Interval,
    /// `-userInfo`
    UserInfo,
    /// `-invalidate`
    Invalidate,
    /// `+mainRunLoop` と `+currentRunLoop`
    MainLoop,
    /// `-addTimer:forMode:`
    Add,
}

/// `NSSlider`・`NSProgressIndicator`・`NSLevelIndicator` の値のメソッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Range {
    /// `-setDoubleValue:`
    SetValue,
    /// `-setMinValue:`
    SetLow,
    /// `-setMaxValue:`
    SetHigh,
    /// `-doubleValue`
    Value,
    /// `-minValue`
    Low,
    /// `-maxValue`
    High,
    /// `-intValue`
    Whole,
    /// `-setNumberOfTickMarks:`
    SetTicks,
    /// `-numberOfTickMarks`
    Ticks,
    /// `-setAllowsTickMarkValuesOnly:`
    SetOnlyTicks,
    /// `-setIndeterminate:`
    SetIndeterminate,
    /// `-isIndeterminate`
    IsIndeterminate,
    /// `-incrementBy:`
    Increment,
    /// `-startAnimation:`
    Start,
    /// `-stopAnimation:`
    Stop,
    /// `-setLevelIndicatorStyle:`
    SetStyle,
    /// `-levelIndicatorStyle`
    Style,
}

/// `NSFont` のメソッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontMethod {
    /// `+fontWithName:size:`
    Named,
    /// `-fontName`
    Name,
    /// `-familyName`
    Family,
    /// `-pointSize`
    Size,
}

/// `NSFontManager` のメソッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Manager {
    /// `+sharedFontManager`
    Shared,
    /// `-convertFont:toHaveTrait:`
    Convert,
    /// `-traitsOfFont:`
    Traits,
}

/// `NSColor` のメソッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorMethod {
    /// `+colorWithSRGBRed:green:blue:alpha:`
    Srgb,
    /// `-redComponent` などの成分。
    Component(Channel),
}

/// `NSApplication` のメソッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Application {
    /// `+sharedApplication`
    Shared,
    /// `-setActivationPolicy:`
    SetActivationPolicy,
    /// `-setDelegate:`
    SetDelegate,
    /// `-stop:`
    Stop,
    /// `-isRunning`
    IsRunning,
}

/// メッセージを送るメソッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sending {
    /// `-[NSApplication run]`
    Run,
    /// `-[NSApplication terminate:]`
    Terminate,
    /// `-[NSApplication finishLaunching]`
    FinishLaunching,
    /// `-[NSWindow performClose:]`。閉じてよいかを聞くものがあれば、それを送る。
    PerformClose,
    /// `performClose:` の問いの答え。
    ShouldClose,
    /// `-[NSButton performClick:]`
    PerformClick,
    /// `-[NSMenu performActionForItemAtIndex:]`
    PerformItem,
    /// `-[NSNotificationCenter postNotificationName:object:]` の次の配り先。
    Post,
}

/// `NSWindow` のメソッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Window {
    /// `-initWithContentRect:styleMask:backing:defer:`
    Init,
    /// `-contentView`
    ContentView,
    /// `-title`
    Title,
    /// `-setTitle:`
    SetTitle,
    /// `-makeKeyAndOrderFront:`
    OrderFront,
    /// `-isVisible`
    IsVisible,
    /// `-close`
    Close,
    /// `-center`
    Center,
    /// `-setIsVisible:`
    SetIsVisible,
    /// `-makeMainWindow`
    MakeMain,
    /// `-isMainWindow`
    IsMain,
    /// `-makeFirstResponder:`
    MakeFirstResponder,
}

/// `NSView` と下のクラスのメソッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    /// `-initWithFrame:`
    Init,
    /// `-addSubview:`
    AddSubview,
    /// `-subviews`
    Subviews,
    /// `-[NSControl stringValue]`
    StringValue,
    /// `-[NSControl setStringValue:]`
    SetStringValue,
    /// `-[NSButton title]`
    ButtonTitle,
    /// 真偽を聞くメソッド。
    Is(Flag),
    /// 持ち物を決めるメソッド。
    Set(Setting),
    /// `-[NSButton state]`
    State,
    /// `-[NSButton allowsMixedState]`
    AllowsMixed,
    /// `-[NSControl font]`
    Font,
    /// `-[NSTextField textColor]`
    TextColor,
    /// `-[NSScrollView borderType]`
    Border,
}

/// 部品の持ち物を決めるメソッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    /// `-[NSButton setTitle:]`
    Title,
    /// `-[NSScrollView setBorderType:]`
    Border,
    /// `-[NSView setAutoresizingMask:]`
    Resizing,
    /// ボタンだけのもの。
    Button(ButtonSetting),
    /// 欄だけのもの。
    Field(FieldSetting),
}

/// ボタンの持ち物を決めるメソッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonSetting {
    /// `-setBezelStyle:`
    Bezel,
    /// `-setState:`
    State,
    /// `-setAllowsMixedState:`
    Mixed,
    /// `-setButtonType:`
    Type,
    /// `-setTarget:`
    Target,
    /// `-setAction:`
    Action,
}

/// 欄の持ち物を決めるメソッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldSetting {
    /// `-setBezeled:`
    Bezeled,
    /// `-setDrawsBackground:`
    Background,
    /// `-setEditable:`
    Editable,
    /// `-setSelectable:`
    Selectable,
    /// `-[NSControl setFont:]` (欄)
    Font,
    /// `-setTextColor:`
    TextColor,
}

/// 部品の真偽。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flag {
    /// `-[NSView isFlipped]`
    Flipped,
    /// `-[NSControl isEnabled]`
    Enabled,
    /// `-[NSTextField isEditable]`
    Editable,
    /// `-[NSTextField isSelectable]`
    Selectable,
    /// `-[NSTextField isBezeled]`
    Bezeled,
}

/// `NSArray` のメソッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Array {
    /// `-count`
    Count,
    /// `-objectAtIndex:`
    ObjectAt,
}

/// 部品を作るクラスのメソッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Factory {
    /// `+[NSTextField labelWithString:]`
    Label,
    /// `+[NSButton buttonWithTitle:target:action:]`
    Button,
}

/// `NSAlert` のメソッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlertMethod {
    /// `-setMessageText:`
    SetMessage,
    /// `-messageText`
    Message,
    /// `-setInformativeText:`
    SetInformative,
    /// `-informativeText`
    Informative,
    /// `-setAlertStyle:`
    SetStyle,
    /// `-alertStyle`
    Style,
    /// `-addButtonWithTitle:`
    AddButton,
    /// `-beginSheetModalForWindow:completionHandler:`
    Begin,
}

/// `NSNotificationCenter` のメソッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CenterMethod {
    /// `+defaultCenter`
    Default,
    /// `-addObserver:selector:name:object:`
    Add,
    /// `-removeObserver:`
    Remove,
    /// `-postNotificationName:object:`
    Post,
}

/// `NSNotification` のメソッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoteMethod {
    /// `-name`
    Name,
    /// `-object`
    Object,
    /// `-userInfo`
    UserInfo,
}
