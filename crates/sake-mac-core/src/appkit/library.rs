//! 自前の AppKit の頁: AppKit のクラスのメソッドの機械語と、そのデータ (クラス、一つだけのアプリと知らせのオブジェクト、
//! 送るセレクタの名前)。
//!
//! メソッドの機械語はホストを呼ぶだけで、状態はホストが持つ。メッセージを送るメソッド (`run`・`terminate:`・
//! `performClick:`) は、ホストに次に送るものを聞いて `objc_msgSend` で送る。ホストは受け手を RDI、セレクタを RSI、引数を RDX に
//! 置いて RAX に 1 を返し、送るものが無ければ RAX に 0 を返す。

use sake_num::len64;

use crate::appkit::Notice;
use crate::appkit::fonts::Channel;
use crate::libsystem::PAGE;
use crate::objc::Definition;
use crate::objc::library::{Call, Code, Root, named};

/// AppKit のインストール名。
pub const APPKIT: &[u8] = b"/System/Library/Frameworks/AppKit.framework/Versions/C/AppKit";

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
    /// `NSArray` のメソッド。
    Array(Array),
    /// 部品を作るクラスのメソッド。
    Factory(Factory),
    /// `NSFont` のメソッド。
    Font(FontMethod),
    /// `NSFontManager` のメソッド。
    Manager(Manager),
    /// `NSColor` のメソッド。
    Color(ColorMethod),
    /// `NSSlider` と `NSProgressIndicator` の値のメソッド。
    Range(Range),
    /// `NSTimer` と `NSRunLoop` のメソッド。
    Timer(TimerMethod),
}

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

/// `NSSlider` と `NSProgressIndicator` の値のメソッド。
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
}

/// 部品の持ち物を決めるメソッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    /// `-[NSButton setTitle:]`
    Title,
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

impl Method {
    /// 全ての呼び出し (番号の順)。
    pub const ALL: [Self; 89] = [
        Self::Application(Application::Shared),
        Self::Application(Application::SetActivationPolicy),
        Self::Application(Application::SetDelegate),
        Self::Sending(Sending::Run),
        Self::Sending(Sending::Terminate),
        Self::Sending(Sending::PerformClick),
        Self::Sending(Sending::FinishLaunching),
        Self::Sending(Sending::PerformClose),
        Self::Sending(Sending::ShouldClose),
        Self::Window(Window::Init),
        Self::Window(Window::ContentView),
        Self::Window(Window::Title),
        Self::Window(Window::SetTitle),
        Self::Window(Window::OrderFront),
        Self::Window(Window::IsVisible),
        Self::Window(Window::Close),
        Self::Window(Window::Center),
        Self::Window(Window::SetIsVisible),
        Self::Window(Window::MakeMain),
        Self::Window(Window::IsMain),
        Self::Window(Window::MakeFirstResponder),
        Self::View(View::Init),
        Self::View(View::AddSubview),
        Self::View(View::Subviews),
        Self::View(View::StringValue),
        Self::View(View::SetStringValue),
        Self::View(View::ButtonTitle),
        Self::View(View::Is(Flag::Flipped)),
        Self::View(View::Is(Flag::Enabled)),
        Self::View(View::Is(Flag::Editable)),
        Self::View(View::Is(Flag::Selectable)),
        Self::View(View::Is(Flag::Bezeled)),
        Self::View(View::Set(Setting::Title)),
        Self::View(View::Set(Setting::Resizing)),
        Self::View(View::Set(Setting::Button(ButtonSetting::Bezel))),
        Self::View(View::Set(Setting::Button(ButtonSetting::Target))),
        Self::View(View::Set(Setting::Button(ButtonSetting::Action))),
        Self::View(View::Set(Setting::Button(ButtonSetting::State))),
        Self::View(View::Set(Setting::Button(ButtonSetting::Mixed))),
        Self::View(View::Set(Setting::Button(ButtonSetting::Type))),
        Self::View(View::State),
        Self::View(View::AllowsMixed),
        Self::View(View::Set(Setting::Field(FieldSetting::Bezeled))),
        Self::View(View::Set(Setting::Field(FieldSetting::Background))),
        Self::View(View::Set(Setting::Field(FieldSetting::Editable))),
        Self::View(View::Set(Setting::Field(FieldSetting::Selectable))),
        Self::Array(Array::Count),
        Self::Array(Array::ObjectAt),
        Self::Factory(Factory::Label),
        Self::Factory(Factory::Button),
        Self::View(View::Font),
        Self::View(View::TextColor),
        Self::View(View::Set(Setting::Field(FieldSetting::Font))),
        Self::View(View::Set(Setting::Field(FieldSetting::TextColor))),
        Self::Font(FontMethod::Named),
        Self::Font(FontMethod::Name),
        Self::Font(FontMethod::Family),
        Self::Font(FontMethod::Size),
        Self::Manager(Manager::Shared),
        Self::Manager(Manager::Convert),
        Self::Manager(Manager::Traits),
        Self::Color(ColorMethod::Srgb),
        Self::Color(ColorMethod::Component(Channel::Red)),
        Self::Color(ColorMethod::Component(Channel::Green)),
        Self::Color(ColorMethod::Component(Channel::Blue)),
        Self::Color(ColorMethod::Component(Channel::Alpha)),
        Self::Range(Range::SetValue),
        Self::Range(Range::SetLow),
        Self::Range(Range::SetHigh),
        Self::Range(Range::Value),
        Self::Range(Range::Low),
        Self::Range(Range::High),
        Self::Range(Range::Whole),
        Self::Range(Range::SetTicks),
        Self::Range(Range::Ticks),
        Self::Range(Range::SetOnlyTicks),
        Self::Range(Range::SetIndeterminate),
        Self::Range(Range::IsIndeterminate),
        Self::Range(Range::Increment),
        Self::Range(Range::Start),
        Self::Range(Range::Stop),
        Self::Timer(TimerMethod::Make),
        Self::Timer(TimerMethod::Schedule),
        Self::Timer(TimerMethod::IsValid),
        Self::Timer(TimerMethod::Interval),
        Self::Timer(TimerMethod::UserInfo),
        Self::Timer(TimerMethod::Invalidate),
        Self::Timer(TimerMethod::MainLoop),
        Self::Timer(TimerMethod::Add),
    ];
}

/// ほかのライブラリから使う番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Imports {
    /// `NSObject` のクラス。
    pub object: Root,
    /// `objc_msgSend`。
    pub send: Send,
    /// C の `exit`。
    pub exit: Exit,
    /// 定数の文字列のクラス (Foundation)。実行ループのモードの名前に使う。
    pub constant: Constant,
}

/// 定数の文字列のクラスの番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Constant(pub u64);

/// `objc_msgSend` の番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Send(pub u64);

/// C の `exit` の番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Exit(pub u64);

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
    /// `NSButton`
    Button,
    /// `NSArray`
    Array,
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
    /// `NSTimer` (Foundation)
    Timer,
    /// `NSRunLoop` (Foundation)
    RunLoop,
}

impl Class {
    /// 全てのクラス (データの頁の順)。
    const ALL: [Self; 17] = [Self::Responder, Self::Application, Self::Notification, Self::Window, Self::View, Self::Control, Self::TextField, Self::Button, Self::Array, Self::Font, Self::FontManager, Self::Color, Self::Switch, Self::Slider, Self::ProgressIndicator, Self::Timer, Self::RunLoop];

    const fn name(self) -> &'static [u8] {
        match self {
            Self::Responder => b"NSResponder",
            Self::Application => b"NSApplication",
            Self::Notification => b"NSNotification",
            Self::Window => b"NSWindow",
            Self::View => b"NSView",
            Self::Control => b"NSControl",
            Self::TextField => b"NSTextField",
            Self::Button => b"NSButton",
            Self::Array => b"NSArray",
            Self::Font => b"NSFont",
            Self::FontManager => b"NSFontManager",
            Self::Color => b"NSColor",
            Self::Switch => b"NSSwitch",
            Self::Slider => b"NSSlider",
            Self::ProgressIndicator => b"NSProgressIndicator",
            Self::Timer => b"NSTimer",
            Self::RunLoop => b"NSRunLoop",
        }
    }

    /// 上のクラス。`None` は `NSObject`。
    const fn superclass(self) -> Option<Self> {
        match self {
            Self::Responder | Self::Notification | Self::Array | Self::Font | Self::FontManager | Self::Color | Self::Timer | Self::RunLoop => None,
            Self::Application | Self::Window | Self::View => Some(Self::Responder),
            Self::Control | Self::ProgressIndicator => Some(Self::View),
            Self::TextField | Self::Button | Self::Switch | Self::Slider => Some(Self::Control),
        }
    }

    /// 取り込めるクラスとメタクラスの名前。
    const fn symbols(self) -> Option<[&'static [u8]; 2]> {
        match self {
            Self::Responder => Some([b"_OBJC_CLASS_$_NSResponder", b"_OBJC_METACLASS_$_NSResponder"]),
            Self::Application => Some([b"_OBJC_CLASS_$_NSApplication", b"_OBJC_METACLASS_$_NSApplication"]),
            Self::Window => Some([b"_OBJC_CLASS_$_NSWindow", b"_OBJC_METACLASS_$_NSWindow"]),
            Self::View => Some([b"_OBJC_CLASS_$_NSView", b"_OBJC_METACLASS_$_NSView"]),
            Self::Control => Some([b"_OBJC_CLASS_$_NSControl", b"_OBJC_METACLASS_$_NSControl"]),
            Self::TextField => Some([b"_OBJC_CLASS_$_NSTextField", b"_OBJC_METACLASS_$_NSTextField"]),
            Self::Button => Some([b"_OBJC_CLASS_$_NSButton", b"_OBJC_METACLASS_$_NSButton"]),
            Self::Font => Some([b"_OBJC_CLASS_$_NSFont", b"_OBJC_METACLASS_$_NSFont"]),
            Self::FontManager => Some([b"_OBJC_CLASS_$_NSFontManager", b"_OBJC_METACLASS_$_NSFontManager"]),
            Self::Color => Some([b"_OBJC_CLASS_$_NSColor", b"_OBJC_METACLASS_$_NSColor"]),
            Self::Switch => Some([b"_OBJC_CLASS_$_NSSwitch", b"_OBJC_METACLASS_$_NSSwitch"]),
            Self::Slider => Some([b"_OBJC_CLASS_$_NSSlider", b"_OBJC_METACLASS_$_NSSlider"]),
            Self::ProgressIndicator => Some([b"_OBJC_CLASS_$_NSProgressIndicator", b"_OBJC_METACLASS_$_NSProgressIndicator"]),
            Self::Timer => Some([b"_OBJC_CLASS_$_NSTimer", b"_OBJC_METACLASS_$_NSTimer"]),
            Self::RunLoop => Some([b"_OBJC_CLASS_$_NSRunLoop", b"_OBJC_METACLASS_$_NSRunLoop"]),
            Self::Notification | Self::Array => None,
        }
    }
}

/// クラスの構造体の大きさ。
const STRUCT: usize = 40;
/// データの頁の中の位置: クラスとメタクラスの組、空のキャッシュ、二つのオブジェクト、`NSApp`、セレクタの名前。
const CACHE: usize = Class::ALL.len() * 2 * STRUCT;
const SHARED: usize = CACHE + 16;
const NOTE: usize = SHARED + 8;
const APP: usize = NOTE + 8;
const MANAGER: usize = APP + 8;
const LOOP: usize = MANAGER + 8;
/// 実行ループのモードの名前を指す変数と、その定数の文字列。
const MODES: usize = LOOP + 8;
const MODE_STRINGS: usize = MODES + 16;
const NAMES: usize = MODE_STRINGS + 2 * 32;

/// 実行ループのモードの、取り込む変数の名前と中身。
const RUN_LOOP_MODES: [(&[u8], &[u8]); 2] = [(b"_NSDefaultRunLoopMode", b"kCFRunLoopDefaultMode"), (b"_NSRunLoopCommonModes", b"kCFRunLoopCommonModes")];

/// 8 ビットの文字の定数の文字列の旗 (clang が作るもの)。
const CONSTANT_FLAGS: u64 = 0x07C8;

/// `performClose:` が送るセレクタ。
const SHOULD_CLOSE: &[u8] = b"windowShouldClose:";

/// 送るセレクタ。
const NOTICES: [(Notice, &[u8]); 5] = [
    (Notice::WillFinishLaunching, b"applicationWillFinishLaunching:"),
    (Notice::DidFinishLaunching, b"applicationDidFinishLaunching:"),
    (Notice::AskAfterLastWindow, b"applicationShouldTerminateAfterLastWindowClosed:"),
    (Notice::Terminate, b"terminate:"),
    (Notice::WillTerminate, b"applicationWillTerminate:"),
];

/// AppKit の頁の中身。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppKit {
    /// コードの頁のバイト列。
    pub code: Vec<u8>,
    /// データの頁のバイト列。
    pub data: Vec<u8>,
    /// 取り込める名前と、番地。
    pub symbols: Vec<(&'static [u8], u64)>,
    /// 登録するクラス。
    pub classes: Vec<Definition>,
    /// 一つだけのアプリのオブジェクト。
    pub shared: u64,
    /// デリゲートに渡す知らせのオブジェクト。
    pub note: u64,
    /// 一つだけの `NSFontManager`。
    pub manager: u64,
    /// 主の実行ループのオブジェクト。
    pub run_loop: u64,
    /// 実行ループのモードの定数の文字列 (既定と共通)。
    pub modes: [u64; 2],
    /// 送るセレクタと、その番地。
    pub selectors: [(Notice, &'static [u8], u64); 5],
    /// `windowShouldClose:` のセレクタの番地。
    pub should_close: u64,
}

impl AppKit {
    /// `name` の番地。
    ///
    /// # 契約
    /// - 後: この頁にある名前なら番地 @test(sake-mac-core appkit::library::tests::every_name_has_its_place)
    #[must_use]
    pub fn find(&self, name: &[u8]) -> Option<u64> {
        named(&self.symbols, name)
    }

    /// `class` のクラスとメタクラスの番地。
    ///
    /// # 契約
    /// - 後: 登録するクラスの番地 @test(sake-mac-core appkit::library::tests::every_name_has_its_place)
    #[must_use]
    pub fn class(&self, class: Class) -> Option<[u64; 2]> {
        self.classes.iter().find(|definition| definition.name == class.name()).map(|definition| [definition.at, definition.meta])
    }
}

/// 組み立てる先と、ほかのライブラリの番地。
struct Assembly {
    code: Code,
    send: Send,
}

impl Assembly {
    /// 4 番目の引数 (RCX は syscall が壊す) を R10 に移してから、ホストを呼んで戻る関数。
    fn ask_with_fourth(&mut self, method: Method) -> u64 {
        let at = self.code.begin();
        // mov r10, rcx
        self.code.put(&[0x49, 0x89, 0xCA]);
        self.code.host(Call::App(method));
        self.code.put(&[0xC3]);
        at
    }

    /// ホストを呼んで戻る関数。
    fn ask(&mut self, method: Method) -> u64 {
        self.code.ask(Call::App(method))
    }

    /// 送るものを `call` で一度だけ聞き、あれば送って戻る関数。
    fn once(&mut self, call: Sending) -> u64 {
        let at = self.code.begin();
        // push rbx (スタックを 16 の倍数にする)
        self.code.put(&[0x53]);
        self.code.host(Call::App(Method::Sending(call)));
        // test rax, rax ; jz 呼び出し (13 バイト) の後ろ
        self.code.put(&[0x48, 0x85, 0xC0, 0x74, 0x0D]);
        self.code.call(self.send.0);
        // pop rbx ; ret
        self.code.put(&[0x5B, 0xC3]);
        at
    }

    /// 閉じてよいかを聞いて送り、答えをホストに渡す関数。
    fn closing(&mut self) -> u64 {
        let at = self.code.begin();
        // push rbx ; mov rbx, rdi (送った先でも窓を覚えておく)
        self.code.put(&[0x53, 0x48, 0x89, 0xFB]);
        self.code.host(Call::App(Method::Sending(Sending::PerformClose)));
        // test rax, rax ; jz 後ろ (呼び出し 13 + mov 3 + mov 3 + ホスト 7 = 26 バイト)
        self.code.put(&[0x48, 0x85, 0xC0, 0x74, 0x1A]);
        self.code.call(self.send.0);
        // mov rdx, rax ; mov rdi, rbx
        self.code.put(&[0x48, 0x89, 0xC2, 0x48, 0x89, 0xDF]);
        self.code.host(Call::App(Method::Sending(Sending::ShouldClose)));
        // pop rbx ; ret
        self.code.put(&[0x5B, 0xC3]);
        at
    }

    /// 次に送るものを `call` で聞いて送ることをくり返し、`tail` を行う関数。
    fn drive(&mut self, call: Sending, tail: impl FnOnce(&mut Code)) -> u64 {
        let send = self.send;
        self.code.each(
            Call::App(Method::Sending(call)),
            |code| {
                code.call(send.0);
                // mov rdx, rax (答えを次に聞くときに渡す)
                code.put(&[0x48, 0x89, 0xC2]);
            },
            tail,
        )
    }
}

/// クラスのメソッド。
type Methods = Vec<(Vec<u8>, u64)>;

fn methods<const N: usize>(list: [(&[u8], u64); N]) -> Methods {
    list.into_iter().map(|(name, at)| (name.to_vec(), at)).collect()
}

/// `base` に置く AppKit。
///
/// # 契約
/// - 後: 取り込める名前と、`NSObject` の下のクラス @test(sake-mac-core appkit::library::tests::every_name_has_its_place)
#[must_use]
pub fn appkit(base: u64, imports: Imports) -> AppKit {
    let mut assembly = Assembly { code: Code { bytes: Vec::new(), base }, send: imports.send };
    let place = |offset: usize| base.wrapping_add(len64(PAGE)).wrapping_add(len64(offset));
    // アプリのオブジェクトを聞き、`NSApp` にも置いて返す。
    let shared = assembly.code.begin();
    assembly.code.host(Call::App(Method::Application(Application::Shared)));
    // mov r11, imm64 ; mov [r11], rax ; ret
    assembly.code.put(&[0x49, 0xBB]);
    assembly.code.put(&place(APP).to_le_bytes());
    assembly.code.put(&[0x49, 0x89, 0x03, 0xC3]);
    let policy = assembly.ask(Method::Application(Application::SetActivationPolicy));
    let delegate = assembly.ask(Method::Application(Application::SetDelegate));
    let run = assembly.drive(Sending::Run, |_| {});
    let terminate = assembly.drive(Sending::Terminate, |code| {
        // xor edi, edi
        code.put(&[0x31, 0xFF]);
        code.call(imports.exit.0);
    });
    let finish = assembly.drive(Sending::FinishLaunching, |_| {});
    let application = methods([(b"setActivationPolicy:", policy), (b"setDelegate:", delegate), (b"run", run), (b"terminate:", terminate), (b"finishLaunching", finish)]);
    let window = methods([
        (b"initWithContentRect:styleMask:backing:defer:", assembly.ask(Method::Window(Window::Init))),
        (b"contentView", assembly.ask(Method::Window(Window::ContentView))),
        (b"title", assembly.ask(Method::Window(Window::Title))),
        (b"setTitle:", assembly.ask(Method::Window(Window::SetTitle))),
        (b"makeKeyAndOrderFront:", assembly.ask(Method::Window(Window::OrderFront))),
        (b"isVisible", assembly.ask(Method::Window(Window::IsVisible))),
        (b"close", assembly.ask(Method::Window(Window::Close))),
        (b"center", assembly.ask(Method::Window(Window::Center))),
        (b"setIsVisible:", assembly.ask(Method::Window(Window::SetIsVisible))),
        (b"makeMainWindow", assembly.ask(Method::Window(Window::MakeMain))),
        (b"isMainWindow", assembly.ask(Method::Window(Window::IsMain))),
        (b"makeFirstResponder:", assembly.ask(Method::Window(Window::MakeFirstResponder))),
        (b"performClose:", assembly.closing()),
    ]);
    let view = methods([
        (b"initWithFrame:", assembly.ask(Method::View(View::Init))),
        (b"addSubview:", assembly.ask(Method::View(View::AddSubview))),
        (b"subviews", assembly.ask(Method::View(View::Subviews))),
        (b"isFlipped", assembly.ask(Method::View(View::Is(Flag::Flipped)))),
        (b"setAutoresizingMask:", assembly.ask(Method::View(View::Set(Setting::Resizing)))),
    ]);
    let array = methods([(b"count", assembly.ask(Method::Array(Array::Count))), (b"objectAtIndex:", assembly.ask(Method::Array(Array::ObjectAt)))]);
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

    let font = methods([
        (b"fontName", assembly.ask(Method::Font(FontMethod::Name))),
        (b"familyName", assembly.ask(Method::Font(FontMethod::Family))),
        (b"pointSize", assembly.ask(Method::Font(FontMethod::Size))),
    ]);
    let font_class = methods([(b"fontWithName:size:", assembly.ask(Method::Font(FontMethod::Named)))]);
    let manager = methods([
        (b"convertFont:toHaveTrait:", assembly.ask_with_fourth(Method::Manager(Manager::Convert))),
        (b"traitsOfFont:", assembly.ask(Method::Manager(Manager::Traits))),
    ]);
    let range = |assembly: &mut Assembly, method| assembly.ask(Method::Range(method));
    let slider = methods([
        (b"doubleValue", range(&mut assembly, Range::Value)),
        (b"setDoubleValue:", range(&mut assembly, Range::SetValue)),
        (b"intValue", range(&mut assembly, Range::Whole)),
        (b"minValue", range(&mut assembly, Range::Low)),
        (b"maxValue", range(&mut assembly, Range::High)),
        (b"setMinValue:", range(&mut assembly, Range::SetLow)),
        (b"setMaxValue:", range(&mut assembly, Range::SetHigh)),
        (b"numberOfTickMarks", range(&mut assembly, Range::Ticks)),
        (b"setNumberOfTickMarks:", range(&mut assembly, Range::SetTicks)),
        (b"setAllowsTickMarkValuesOnly:", range(&mut assembly, Range::SetOnlyTicks)),
        (b"setTarget:", assembly.ask(Method::View(View::Set(Setting::Button(ButtonSetting::Target))))),
        (b"setAction:", assembly.ask(Method::View(View::Set(Setting::Button(ButtonSetting::Action))))),
    ]);
    let indicator = methods([
        (b"doubleValue", range(&mut assembly, Range::Value)),
        (b"setDoubleValue:", range(&mut assembly, Range::SetValue)),
        (b"minValue", range(&mut assembly, Range::Low)),
        (b"maxValue", range(&mut assembly, Range::High)),
        (b"setMinValue:", range(&mut assembly, Range::SetLow)),
        (b"setMaxValue:", range(&mut assembly, Range::SetHigh)),
        (b"isIndeterminate", range(&mut assembly, Range::IsIndeterminate)),
        (b"setIndeterminate:", range(&mut assembly, Range::SetIndeterminate)),
        (b"incrementBy:", range(&mut assembly, Range::Increment)),
        (b"startAnimation:", range(&mut assembly, Range::Start)),
        (b"stopAnimation:", range(&mut assembly, Range::Stop)),
    ]);
    let timer = methods([
        (b"isValid", assembly.ask(Method::Timer(TimerMethod::IsValid))),
        (b"timeInterval", assembly.ask(Method::Timer(TimerMethod::Interval))),
        (b"userInfo", assembly.ask(Method::Timer(TimerMethod::UserInfo))),
        (b"invalidate", assembly.ask(Method::Timer(TimerMethod::Invalidate))),
    ]);
    let timer_class = methods([
        (b"timerWithTimeInterval:target:selector:userInfo:repeats:", assembly.ask_with_fourth(Method::Timer(TimerMethod::Make))),
        (b"scheduledTimerWithTimeInterval:target:selector:userInfo:repeats:", assembly.ask_with_fourth(Method::Timer(TimerMethod::Schedule))),
    ]);
    let run_loop = methods([(b"addTimer:forMode:", assembly.ask_with_fourth(Method::Timer(TimerMethod::Add)))]);
    let main_loop = assembly.ask(Method::Timer(TimerMethod::MainLoop));
    let run_loop_class = methods([(b"mainRunLoop", main_loop), (b"currentRunLoop", main_loop)]);
    let manager_class = methods([(b"sharedFontManager", assembly.ask(Method::Manager(Manager::Shared)))]);
    let color = methods([
        (b"redComponent", assembly.ask(Method::Color(ColorMethod::Component(Channel::Red)))),
        (b"greenComponent", assembly.ask(Method::Color(ColorMethod::Component(Channel::Green)))),
        (b"blueComponent", assembly.ask(Method::Color(ColorMethod::Component(Channel::Blue)))),
        (b"alphaComponent", assembly.ask(Method::Color(ColorMethod::Component(Channel::Alpha)))),
    ]);
    let color_class = methods([(b"colorWithSRGBRed:green:blue:alpha:", assembly.ask(Method::Color(ColorMethod::Srgb)))]);

    let at = |class: Class| {
        let before = Class::ALL.iter().take_while(|known| **known != class).count();
        let here = before.saturating_mul(2 * STRUCT);
        [place(here), place(here.saturating_add(STRUCT))]
    };
    let mut data = Vec::new();
    let mut classes = Vec::new();
    let mut symbols = Vec::new();
    let [_, root_meta] = at(Class::Responder);
    for class in Class::ALL {
        let [here, meta] = at(class);
        // クラス: isa はメタクラス。メタクラス: isa は根のメタクラス。上のクラスは表 (`classes`) で決めるので、ここでは 0
        for isa in [meta, root_meta] {
            for word in [isa, 0, place(CACHE), 0, 0] {
                data.extend_from_slice(&word.to_le_bytes());
            }
        }
        let (instance, meta_methods): (&Methods, &[&Methods]) = match class {
            Class::Application => (&application, &[]),
            Class::Window => (&window, &[]),
            Class::View => (&view, &[]),
            Class::Array => (&array, &[]),
            Class::Control => (&control, &[]),
            Class::TextField => (&field, &[&label]),
            Class::Button => (&button, &[&pushed]),
            Class::Font => (&font, &[&font_class]),
            Class::FontManager => (&manager, &[&manager_class]),
            Class::Color => (&color, &[&color_class]),
            Class::Switch => (&switch, &[]),
            Class::Slider => (&slider, &[]),
            Class::ProgressIndicator => (&indicator, &[]),
            Class::Timer => (&timer, &[&timer_class]),
            Class::RunLoop => (&run_loop, &[&run_loop_class]),
            Class::Responder | Class::Notification => (const { &Vec::new() }, &[]),
        };
        let mut class_methods: Methods = meta_methods.iter().flat_map(|list| list.iter().cloned()).collect();
        if class == Class::Application {
            class_methods.push((b"sharedApplication".to_vec(), shared));
        }
        let superclass = match class.superclass() {
            Some(superclass) => {
                let [superclass, _] = at(superclass);
                superclass
            }
            None => imports.object.0,
        };
        classes.push(Definition { at: here, meta, superclass: Some(superclass), name: class.name().to_vec(), instance_start: 8, instance_size: 8, methods: instance.clone(), class_methods, ivars: Vec::new() });
        if let Some([name, meta_name]) = class.symbols() {
            symbols.push((name, here));
            symbols.push((meta_name, meta));
        }
    }
    data.resize(SHARED, 0);
    for class in [Class::Application, Class::Notification] {
        let [isa, _] = at(class);
        data.extend_from_slice(&isa.to_le_bytes());
    }
    // (`NSApp` は `sharedApplication` までは nil)
    data.resize(MANAGER, 0);
    let [manager_isa, _] = at(Class::FontManager);
    data.extend_from_slice(&manager_isa.to_le_bytes());
    let [loop_isa, _] = at(Class::RunLoop);
    data.extend_from_slice(&loop_isa.to_le_bytes());
    // (取り込む変数は、定数の文字列を指す)
    for number in 0..RUN_LOOP_MODES.len() {
        let string = place(MODE_STRINGS.saturating_add(number.saturating_mul(32)));
        data.extend_from_slice(&string.to_le_bytes());
    }
    data.resize(NAMES, 0);
    let mut modes = [0; 2];
    for (number, ((symbol, text), slot)) in RUN_LOOP_MODES.into_iter().zip(&mut modes).enumerate() {
        let string = MODE_STRINGS.saturating_add(number.saturating_mul(32));
        let characters = place(data.len());
        data.extend_from_slice(text);
        data.push(0);
        // 定数の文字列: isa、旗 (8 ビットの文字)、文字の番地、長さ
        let words = [imports.constant.0, CONSTANT_FLAGS, characters, sake_num::len64(text.len())];
        for (word, at) in words.into_iter().zip((string..).step_by(8)) {
            if let Some(slot) = data.get_mut(at..at.saturating_add(8)) {
                slot.copy_from_slice(&word.to_le_bytes());
            }
        }
        symbols.push((symbol, place(MODES.saturating_add(number.saturating_mul(8)))));
        *slot = place(string);
    }
    symbols.push((b"_NSApp".as_slice(), place(APP)));
    let selectors = NOTICES.map(|(notice, name)| {
        let here = place(data.len());
        data.extend_from_slice(name);
        data.push(0);
        (notice, name, here)
    });
    let should_close = place(data.len());
    data.extend_from_slice(SHOULD_CLOSE);
    data.push(0);
    AppKit { code: assembly.code.bytes, data, symbols, classes, shared: place(SHARED), note: place(NOTE), manager: place(MANAGER), run_loop: place(LOOP), modes, selectors, should_close }
}

#[cfg(test)]
mod tests;
