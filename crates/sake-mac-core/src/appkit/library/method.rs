//! AppKit のメソッドのホストの呼び出しの一覧。

use super::{AlertMethod, Application, Array, ButtonSetting, ColorMethod, Factory, FieldSetting, Flag, FontMethod, Manager, Range, Sending, Setting, TimerMethod, View, Window};
use crate::appkit::fonts::Channel;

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
    /// `NSSlider`・`NSProgressIndicator`・`NSLevelIndicator` の値のメソッド。
    Range(Range),
    /// `NSTimer` と `NSRunLoop` のメソッド。
    Timer(TimerMethod),
}

impl Method {
    /// 全ての呼び出し (番号の順)。
    pub const ALL: [Self; 99] = [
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
        Self::Alert(AlertMethod::SetMessage),
        Self::Alert(AlertMethod::Message),
        Self::Alert(AlertMethod::SetInformative),
        Self::Alert(AlertMethod::Informative),
        Self::Alert(AlertMethod::SetStyle),
        Self::Alert(AlertMethod::Style),
        Self::Alert(AlertMethod::AddButton),
        Self::Alert(AlertMethod::Begin),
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
        Self::Range(Range::SetStyle),
        Self::Range(Range::Style),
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
