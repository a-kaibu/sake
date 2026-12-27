//! AppKit のメソッド。知らせる順番と窓と部品の状態は `sake_mac_core::appkit` が持ち、ここはゲストの引数を読んで答える。
//!
//! どのメソッドも、作り方を測ったクラスそのもののオブジェクトだけが受ける (下のクラスは名前を付けて止まる)。

use sake_core::host::{Clock, Console};
use kome::Instant;
use sake_files::store::Store;
use sake_guestmem::region::Region;
use std::collections::VecDeque;

use sake_mac_core::appkit::library::{AppKit, Application, Array, Class, Factory, Flag, Method, Range, Sending, TimerMethod, View, Window};
use sake_mac_core::appkit::timers::{self, Making, Rung, Timers};
use sake_mac_core::appkit::range::{Amount, Bar, Slider};
use sake_mac_core::appkit::library::{ButtonSetting, ColorMethod, FieldSetting, FontMethod, Manager, Setting};
use sake_mac_core::appkit::fonts::{Face, Font, Points, Srgb, Trait};
use sake_mac_core::appkit::views::{self, Action, Caret, Child, Click, Handing, Ink, Kind, Opening, Look, Pressed, Refused, Screen, Sends, Style, Switch, Target, Toggle, Tuning, Wiring};
use sake_mac_core::objc::Ancestor;
use sake_mac_core::appkit::{Lifecycle, Notice, scene};
use sake_num::len64;
use sake_ordered::BTreeMap;
use sake_process::input::Input;
use sake_scene::Scene;
use sake_x64::{Cpu, Reg, XmmReg};

use super::{Messaging, unhandled};
use crate::calls::{Service, Stop};
use crate::end;

/// `initWithFrame:` で作ったボタンの題。
const UNTITLED: &[u16] = &[0x42, 0x75, 0x74, 0x74, 0x6F, 0x6E];

/// レジスタの BOOL の引数 (下の 8 ビット)。
const fn yes(value: u64) -> bool {
    let [low, ..] = value.to_le_bytes();
    low != 0
}

/// ボタンの `stringValue` (状態の数)。
const fn written(toggle: Toggle) -> &'static [u16] {
    match toggle.value() {
        0 => &[0x30],
        1 => &[0x31],
        _ => &[0x2D, 0x31],
    }
}

/// `setButtonType:` の見た目。8 以上は押した後の状態を測っていない。
const fn look(kind: u64) -> Option<Look> {
    match kind {
        3 => Some(Look::CheckBox),
        4 => Some(Look::Radio),
        1 | 2 | 6 => Some(Look::Toggle),
        0 | 5 | 7 => Some(Look::Push),
        _ => None,
    }
}

/// アプリの状態。
#[derive(Debug)]
pub(super) struct App {
    page: AppKit,
    /// デリゲート (無ければ 0)。
    delegate: u64,
    lifecycle: Lifecycle,
    screen: Screen,
    /// `NSArray` の番地から、中のオブジェクト。
    arrays: BTreeMap<u64, Vec<u64>>,
    /// 作ったフォントのオブジェクト。同じフォントは同じオブジェクトで、手放さない。
    fonts: BTreeMap<Font, u64>,
    /// `NSColor` の番地から色。`None` は欄の初めの文字の色で、成分は測っていない。
    colors: BTreeMap<u64, Option<Srgb>>,
    /// 欄の初めの文字の色のオブジェクト。
    text_color: Option<u64>,
    /// 画面を操作する呼ぶ側がいる。起動の後の `run` は、操作を待つ。
    interactive: bool,
    /// 操作で送ることになった、まだ送っていないメッセージ。
    pressed: VecDeque<Queued>,
    timers: Timers,
    /// 動作を送ったタイマー。次に `run` が聞くのは、その動作が戻った後。
    firing: Option<u64>,
}

/// 操作で送ることになったもの。
#[derive(Clone, Copy, Debug)]
enum Queued {
    /// 相手の決まったメッセージ。
    Message(Message),
    /// 相手の無い動作。応答の連なりを辿って受けるものに送る。
    Chain { selector: u64, sender: u64 },
}

/// 動作のセレクタの名前の長さの上限。
const SELECTOR_MOST: usize = 1024;

const fn receiver() -> Stop {
    unhandled(end::Messaging::Receiver)
}

const fn argument() -> Stop {
    unhandled(end::Messaging::Argument)
}

impl App {
    pub(super) fn new(page: &AppKit) -> Self {
        Self { page: page.clone(), delegate: 0, lifecycle: Lifecycle::new(), screen: Screen::default(), arrays: BTreeMap::new(), fonts: BTreeMap::new(), colors: BTreeMap::new(), text_color: None, interactive: false, pressed: VecDeque::new(), timers: Timers::default(), firing: None }
    }

    /// 画面を操作する呼ぶ側がいることにする。
    pub(super) const fn interact(&mut self) {
        self.interactive = true;
    }

    /// 次に鳴るタイマーの時刻。
    pub(super) fn deadline(&self) -> Option<u64> {
        self.timers.deadline()
    }

    /// 今の画面の木。
    pub(super) fn scene(&self) -> Scene {
        scene::scene(&self.screen)
    }

    /// 番号 `serial` の部品を押す。ボタンの動作は、`run` が次に送る。
    ///
    /// # 契約
    /// - 拒む: 押せない部品は、その理由
    /// - 後: ボタンなら動作を一つ溜める @test(sake-mac::messaging an_agent_types_and_presses)
    pub(super) fn press(&mut self, serial: u32) -> Result<(), Refused> {
        let pressed = self.screen.press(serial)?;
        self.queue(pressed);
        Ok(())
    }

    /// 操作の結果の動作を溜める。
    fn queue(&mut self, pressed: Pressed) {
        match pressed {
            Pressed::Send { target: Target(receiver), action: Action(selector), sender } => self.pressed.push_back(Queued::Message(Message { receiver, selector, argument: sender })),
            Pressed::Chain { action: Action(selector), sender } => self.pressed.push_back(Queued::Chain { selector, sender }),
            Pressed::Focused | Pressed::Nothing => {}
        }
    }

    /// 番号 `serial` の欄の中身か、スライダーの値を置き換える。
    pub(super) fn set_value(&mut self, serial: u32, units: &[u16]) -> Result<(), Refused> {
        let put = self.screen.put(serial, units)?;
        self.queue(put);
        Ok(())
    }

    /// 入力先の欄に打つ。
    pub(super) fn type_text(&mut self, units: &[u16]) -> Result<(), Refused> {
        self.screen.type_text(units)
    }

    /// `class` のクラスの番地。
    fn class(&self, class: Class) -> Result<u64, Stop> {
        let [at, _] = self.page.class(class).ok_or_else(|| Stop::End(crate::end::state("AppKit のクラスが表に無い")))?;
        Ok(at)
    }

    /// 解放するオブジェクト `at` の状態を捨てる。
    ///
    /// # 契約
    /// - 拒む: 窓と、下の部品を持つ部品の解放は `Unsupported` @test(sake-mac::messaging a_view_with_subviews_is_not_deallocated)
    /// - 後: `at` の状態は無い
    pub(super) fn forget(&mut self, at: u64) -> Result<(), Stop> {
        if self.screen.windows.contains_key(&at) || self.screen.views.get(&at).is_some_and(|view| !view.subviews.is_empty()) {
            return Err(receiver());
        }
        self.screen.views.remove(&at);
        self.arrays.remove(&at);
        self.timers.forget(at);
        self.colors.remove(&at);
        Ok(())
    }
}

/// 倍精度の引数。
fn double(cpu: &Cpu, at: usize) -> Result<f64, Stop> {
    let register = XmmReg::ALL.get(at).ok_or_else(argument)?;
    let [a, b, c, d, e, f, g, h, ..] = cpu.xmm(*register).to_le_bytes();
    Ok(f64::from_le_bytes([a, b, c, d, e, f, g, h]))
}

/// 倍精度の戻り値を XMM0 に置く。
fn return_double(cpu: &mut Cpu, bits: u64) -> Result<(), Stop> {
    let register = XmmReg::ALL.first().ok_or_else(argument)?;
    cpu.set_xmm(*register, u128::from(bits));
    Ok(())
}

/// 送るメッセージ。
#[derive(Clone, Copy, Debug)]
struct Message {
    receiver: u64,
    selector: u64,
    argument: u64,
}

const fn send(cpu: &mut Cpu, message: Option<Message>) {
    if let Some(Message { receiver, selector, argument }) = message {
        cpu.set_reg(Reg::Rdi, receiver);
        cpu.set_reg(Reg::Rsi, selector);
        cpu.set_reg(Reg::Rdx, argument);
        cpu.set_reg(Reg::Rax, 1);
    } else {
        cpu.set_reg(Reg::Rax, 0);
    }
}

/// 倍精度で返す値。
#[derive(Clone, Copy)]
enum Number {
    Value,
    Low,
    High,
}

/// 次に送るものを聞くメソッド。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Next {
    Run,
    Terminate,
    Launch,
}

/// `NSApplication` のメソッドの答え。
fn application(state: &mut App, this: u64, method: Application, value: u64) -> Result<u64, Stop> {
    if method == Application::Shared {
        // (クラスへ送るメソッドは、`NSApplication` そのものだけが受ける。下のクラスの一つだけのアプリは作り方が違う)
        if this != state.class(Class::Application)? {
            return Err(receiver());
        }
        return Ok(state.page.shared);
    }
    if this != state.page.shared {
        return Err(receiver());
    }
    if method == Application::SetDelegate {
        state.delegate = value;
        return Ok(0);
    }
    // (測ったのは普通のアプリ (0) だけ)
    if value != 0 {
        return Err(argument());
    }
    Ok(1)
}

/// 部品 `kind` の `flag`。測った組の他は `Unsupported`。
const fn answer(flag: Flag, kind: &Kind) -> Result<bool, Stop> {
    match (flag, kind) {
        (Flag::Enabled, Kind::Field { .. } | Kind::Button { .. }) => Ok(true),
        (Flag::Editable, Kind::Field { style, .. }) => Ok(style.editable),
        (Flag::Selectable, Kind::Field { style, .. }) => Ok(style.selectable()),
        (Flag::Bezeled, Kind::Field { style, .. }) => Ok(style.bezeled),
        // (`isFlipped` を測ったのは素の部品だけで、スイッチの真偽は測っていない)
        (Flag::Flipped, Kind::View) => Ok(false),
        (Flag::Flipped, Kind::Field { .. } | Kind::Button { .. }) | (Flag::Enabled, Kind::View) | (Flag::Editable | Flag::Selectable | Flag::Bezeled, Kind::View | Kind::Button { .. }) | (_, Kind::Switch { .. } | Kind::Slider { .. } | Kind::Bar { .. }) => Err(receiver()),
    }
}

fn app(messaging: &mut Messaging) -> Result<&mut App, Stop> {
    messaging.app.as_mut().ok_or_else(receiver)
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// デリゲートが `selector` を受けるか。
    fn responds(&mut self, messaging: &Messaging, delegate: u64, selector: &[u8]) -> Result<bool, Stop> {
        if delegate == 0 {
            return Ok(false);
        }
        let isa = self.pointer(delegate)?;
        Ok(messaging.runtime.lookup(isa, selector).is_some())
    }

    /// `class` のオブジェクトを作る。`owned` でなければ自動解放する。
    fn instance(&mut self, messaging: &mut Messaging, class: Class) -> Result<u64, Stop> {
        let isa = app(messaging)?.class(class)?;
        self.autoreleased(messaging, isa, &[])
    }

    /// 部品 `at` の種類。
    fn kind(messaging: &mut Messaging, at: u64) -> Result<&mut Kind, Stop> {
        app(messaging)?.screen.views.get_mut(&at).map(|view| &mut view.kind).ok_or_else(receiver)
    }

    /// `method` を行う。
    ///
    /// # 契約
    /// - 拒む: 測っていない使い方と、来ることの無いイベントを待つ `run` は `Unsupported` @test(sake-mac::messaging an_application_waiting_for_events_stops)
    /// - 後: macOS と同じ答えと知らせの順 @test(sake-mac::messaging a_window_with_a_button_answers_as_on_macos)
    pub(super) fn app_call(&mut self, messaging: &mut Messaging, cpu: &mut Cpu, method: Method) -> Result<(), Stop> {
        let (this, value) = (cpu.reg(Reg::Rdi), cpu.reg(Reg::Rdx));
        let answer = match method {
            Method::Application(method) => application(app(messaging)?, this, method, value)?,
            Method::Sending(Sending::PerformClick) => {
                let message = match app(messaging)?.screen.click(this) {
                    Click::Sends(Sends::To(Target(target), Action(action))) => Some(Message { receiver: target, selector: action, argument: this }),
                    Click::Sends(Sends::Nothing) => None,
                    // (相手の無い動作が辿る応答の連なりは測っていない)
                    Click::Sends(Sends::Chain) | Click::Mixed => return Err(argument()),
                    Click::NotButton => return Err(receiver()),
                };
                send(cpu, message);
                return Ok(());
            }
            Method::Sending(Sending::Run) => return self.next_message(messaging, cpu, Next::Run),
            Method::Sending(Sending::Terminate) => return self.next_message(messaging, cpu, Next::Terminate),
            Method::Sending(Sending::FinishLaunching) => return self.next_message(messaging, cpu, Next::Launch),
            Method::Sending(Sending::PerformClose) => return self.ask_close(messaging, cpu),
            Method::Sending(Sending::ShouldClose) => {
                // (BOOL は下の 8 ビット)
                if yes(value) {
                    Self::close(messaging, this)?;
                }
                0
            }
            Method::Font(FontMethod::Size) => {
                let font = Self::font_at(messaging, this)?;
                return return_double(cpu, font.size.bits());
            }
            Method::Color(ColorMethod::Component(channel)) => {
                let color = app(messaging)?.colors.get(&this).copied().ok_or_else(receiver)?.ok_or_else(receiver)?;
                return return_double(cpu, color.bits(channel));
            }
            Method::Font(method) => self.font_call(messaging, cpu, method)?,
            Method::Timer(method) => return self.timer_call(messaging, cpu, method),
            Method::Range(Range::Value) => return Self::range_number(messaging, cpu, Number::Value),
            Method::Range(Range::Low) => return Self::range_number(messaging, cpu, Number::Low),
            Method::Range(Range::High) => return Self::range_number(messaging, cpu, Number::High),
            Method::Range(method) => Self::range(messaging, cpu, method)?,
            Method::Manager(method) => self.manager(messaging, cpu, method)?,
            Method::Color(ColorMethod::Srgb) => self.srgb(messaging, cpu)?,
            Method::Window(method) => self.window(messaging, this, method, value)?,
            Method::View(method) => self.view(messaging, this, method, value)?,
            Method::Array(method) => {
                let array = app(messaging)?.arrays.get(&this).ok_or_else(receiver)?;
                match method {
                    Array::Count => len64(array.len()),
                    Array::ObjectAt => {
                        let found = usize::try_from(value).ok().and_then(|index| array.get(index));
                        found.copied().ok_or_else(argument)?
                    }
                }
            }
            Method::Factory(Factory::Button) => self.button(messaging, cpu)?,
            Method::Factory(Factory::Label) => {
                if this != app(messaging)?.class(Class::TextField)? {
                    return Err(receiver());
                }
                let value = self.units(messaging, value)?;
                let at = self.instance(messaging, Class::TextField)?;
                app(messaging)?.screen.place(at, Kind::Field { value, caret: Caret::End, style: Style::LABEL, ink: Ink::default() });
                at
            }
        };
        cpu.set_reg(Reg::Rax, answer);
        Ok(())
    }

    /// 倍精度を返す値のメソッド。
    fn range_number(messaging: &mut Messaging, cpu: &mut Cpu, number: Number) -> Result<(), Stop> {
        let (value, ends) = match Self::kind(messaging, cpu.reg(Reg::Rdi))? {
            Kind::Slider { slider, .. } => (slider.value(), slider.ends()),
            Kind::Bar { bar, .. } => (bar.value(), bar.ends()),
            Kind::View | Kind::Field { .. } | Kind::Button { .. } | Kind::Switch { .. } => return Err(receiver()),
        };
        let amount = match number {
            Number::Value => value,
            Number::Low => ends.low,
            Number::High => ends.high,
        };
        return_double(cpu, amount.bits())
    }

    /// ほかの値のメソッド。
    fn range(messaging: &mut Messaging, cpu: &Cpu, method: Range) -> Result<u64, Stop> {
        let (this, word) = (cpu.reg(Reg::Rdi), cpu.reg(Reg::Rdx));
        let number = || Amount::new(double(cpu, 0)?).ok_or_else(argument);
        let tuning = match method {
            Range::SetValue => Tuning::Value(number()?),
            Range::SetLow => Tuning::Low(number()?),
            Range::SetHigh => Tuning::High(number()?),
            Range::Increment => Tuning::Increment(number()?),
            // (負の目盛りの数は測っていない)
            Range::SetTicks => Tuning::Ticks(u32::try_from(word.cast_signed()).map_err(|_| argument())?),
            Range::SetOnlyTicks => Tuning::OnlyTicks(yes(word)),
            Range::SetIndeterminate => Tuning::Indeterminate(yes(word)),
            Range::Start => Tuning::Animate(true),
            Range::Stop => Tuning::Animate(false),
            Range::Whole | Range::Ticks | Range::IsIndeterminate => {
                return match (method, Self::kind(messaging, this)?) {
                    // (`int` の戻り値は下の 32 ビット)
                    (Range::Whole, Kind::Slider { slider, .. }) => Ok(u64::from(slider.value().whole().ok_or_else(argument)?.cast_unsigned())),
                    (Range::Ticks, Kind::Slider { slider, .. }) => Ok(u64::from(slider.ticks())),
                    (Range::IsIndeterminate, Kind::Bar { bar, .. }) => Ok(u64::from(bar.indeterminate)),
                    _ => Err(receiver()),
                };
            }
            Range::Value | Range::Low | Range::High => return Err(receiver()),
        };
        if !app(messaging)?.screen.tune(this, tuning) {
            return Err(argument());
        }
        Ok(0)
    }

    /// `NSWindow` のメソッド。
    fn window(&mut self, messaging: &mut Messaging, this: u64, method: Window, value: u64) -> Result<u64, Stop> {
        match method {
            Window::Init => {
                // (コードで窓を作るアプリは、`NSWindow` の下のクラスを作って `super` で初める)
                let isa = self.pointer(this)?;
                let window = app(messaging)?.class(Class::Window)?;
                if !messaging.runtime.inherits(isa, Ancestor(window)) {
                    return Err(receiver());
                }
                // (中身の部品は窓が持つので、自動解放しない)
                let content = self.instance(messaging, Class::View)?;
                messaging.objects.retain(content);
                app(messaging)?.screen.open(Opening { window: this, content, style: value });
                Ok(this)
            }
            Window::ContentView => Ok(Self::shown(messaging, this)?.content),
            Window::Title => {
                let title = Self::shown(messaging, this)?.title.clone();
                self.made(messaging, title)
            }
            Window::SetTitle => {
                let title = self.units(messaging, value)?;
                Self::shown(messaging, this)?.title = title;
                Ok(0)
            }
            Window::OrderFront => {
                Self::shown(messaging, this)?;
                app(messaging)?.screen.order_front(this);
                Ok(0)
            }
            Window::IsVisible => Ok(u64::from(Self::shown(messaging, this)?.visible)),
            Window::Close => {
                Self::close(messaging, this)?;
                Ok(0)
            }
            Window::Center => {
                // (窓の位置を読むメソッドは無く、画面の木にも位置は無いので、中央に置いて変わるものは無い)
                Self::shown(messaging, this)?;
                Ok(0)
            }
            Window::SetIsVisible => {
                Self::shown(messaging, this)?;
                // (隠すほうは測っていない)
                if !yes(value) {
                    return Err(argument());
                }
                app(messaging)?.screen.show(this);
                Ok(0)
            }
            // (測ったのは `run` に入る前のアプリで、主な窓にはならない)
            Window::MakeMain | Window::IsMain => {
                Self::shown(messaging, this)?;
                if app(messaging)?.lifecycle.ran() {
                    return Err(receiver());
                }
                Ok(0)
            }
            Window::MakeFirstResponder => {
                if !app(messaging)?.screen.respond(Handing { window: this, target: value }) {
                    return Err(receiver());
                }
                Ok(1)
            }
        }
    }

    /// 窓 `at` を閉じる。
    fn close(messaging: &mut Messaging, at: u64) -> Result<(), Stop> {
        Self::shown(messaging, at)?;
        let state = app(messaging)?;
        if state.screen.close(at) {
            state.lifecycle.closed_last_window();
        }
        Ok(())
    }

    /// `performClose:`: 窓が `windowShouldClose:` を受けるなら送り、受けないなら閉じる。
    fn ask_close(&mut self, messaging: &mut Messaging, cpu: &mut Cpu) -> Result<(), Stop> {
        let this = cpu.reg(Reg::Rdi);
        let window = Self::shown(messaging, this)?;
        // (出ていない窓と、閉じるボタンの無い窓は測っていない)
        if !window.visible || !window.closable {
            return Err(receiver());
        }
        let name = b"windowShouldClose:";
        if self.responds(messaging, this, name)? {
            let selector = app(messaging)?.page.should_close;
            send(cpu, Some(Message { receiver: this, selector, argument: this }));
        } else {
            Self::close(messaging, this)?;
            send(cpu, None);
        }
        Ok(())
    }

    /// 窓 `at`。
    fn shown(messaging: &mut Messaging, at: u64) -> Result<&mut views::Window, Stop> {
        app(messaging)?.screen.windows.get_mut(&at).ok_or_else(receiver)
    }

    /// `+[NSButton buttonWithTitle:target:action:]`。
    fn button(&mut self, messaging: &mut Messaging, cpu: &Cpu) -> Result<u64, Stop> {
        let (this, title, target, action) = (cpu.reg(Reg::Rdi), cpu.reg(Reg::Rdx), cpu.reg(Reg::R10), cpu.reg(Reg::R8));
        if this != app(messaging)?.class(Class::Button)? {
            return Err(receiver());
        }
        // (相手の無い動作は応答の連なりを辿る。測っていない)
        if target == 0 {
            return Err(argument());
        }
        let title = self.units(messaging, title)?;
        let at = self.instance(messaging, Class::Button)?;
        app(messaging)?.screen.place(at, Kind::Button { title, wiring: Wiring { target, action }, bezel: 0, toggle: Toggle::Two(false), look: Look::Push });
        Ok(at)
    }

    /// `NSView` と下のクラスのメソッド。
    fn view(&mut self, messaging: &mut Messaging, this: u64, method: View, value: u64) -> Result<u64, Stop> {
        match method {
            View::Init => {
                let isa = self.pointer(this)?;
                let kind = if isa == app(messaging)?.class(Class::View)? {
                    Kind::View
                } else if isa == app(messaging)?.class(Class::TextField)? {
                    Kind::Field { value: Vec::new(), caret: Caret::End, style: Style::FIELD, ink: Ink::default() }
                } else if isa == app(messaging)?.class(Class::Switch)? {
                    Kind::Switch { switch: Switch::default(), wiring: Wiring::default() }
                } else if isa == app(messaging)?.class(Class::Slider)? {
                    Kind::Slider { slider: Slider::default(), wiring: Wiring::default() }
                } else if isa == app(messaging)?.class(Class::ProgressIndicator)? {
                    Kind::Bar { bar: Bar::default(), animating: false }
                } else if isa == app(messaging)?.class(Class::Button)? {
                    Kind::Button { title: UNTITLED.to_vec(), wiring: Wiring::default(), bezel: 0, toggle: Toggle::Two(false), look: Look::Push }
                } else {
                    return Err(receiver());
                };
                app(messaging)?.screen.place(this, kind);
                Ok(this)
            }
            View::AddSubview => {
                let screen = &mut app(messaging)?.screen;
                let loose = screen.views.get(&value).is_some_and(|view| view.parent.is_none());
                if !screen.add(Child { parent: this, child: value }) {
                    return Err(argument());
                }
                // (上の部品が下の部品を持つ。移すだけなら持ち主の数は変わらない)
                if loose {
                    messaging.objects.retain(value);
                }
                Ok(0)
            }
            View::Subviews => {
                let below = app(messaging)?.screen.views.get(&this).map(|view| view.subviews.clone()).ok_or_else(receiver)?;
                let at = self.instance(messaging, Class::Array)?;
                app(messaging)?.arrays.insert(at, below);
                Ok(at)
            }
            View::SetStringValue => {
                let units = self.units(messaging, value)?;
                if !app(messaging)?.screen.assign(this, units) {
                    return Err(receiver());
                }
                Ok(0)
            }
            View::StringValue => {
                let units = match Self::kind(messaging, this)? {
                    Kind::Field { value, .. } => value.clone(),
                    Kind::Button { toggle, .. } => written(*toggle).to_vec(),
                    Kind::Switch { switch, .. } => switch.written(),
                    Kind::Slider { slider, .. } => slider.value().written(),
                    Kind::View | Kind::Bar { .. } => return Err(receiver()),
                };
                self.made(messaging, units)
            }
            View::ButtonTitle => {
                let units = match Self::kind(messaging, this)? {
                    Kind::Button { title, .. } => title.clone(),
                    Kind::View | Kind::Field { .. } | Kind::Switch { .. } | Kind::Slider { .. } | Kind::Bar { .. } => return Err(receiver()),
                };
                self.made(messaging, units)
            }
            View::Is(flag) => Ok(u64::from(answer(flag, Self::kind(messaging, this)?)?)),
            View::State => match Self::kind(messaging, this)? {
                Kind::Switch { switch, .. } => Ok(switch.state().cast_unsigned()),
                Kind::Button { toggle, .. } => Ok(toggle.value().cast_unsigned()),
                Kind::View | Kind::Field { .. } | Kind::Slider { .. } | Kind::Bar { .. } => Err(receiver()),
            },
            View::AllowsMixed => Ok(u64::from(matches!(Self::toggle(messaging, this)?, Toggle::Three(_)))),
            View::Font => {
                let set = match Self::kind(messaging, this)? {
                    Kind::Field { ink, .. } => ink.font,
                    Kind::Button { .. } => None,
                    Kind::View | Kind::Switch { .. } | Kind::Slider { .. } | Kind::Bar { .. } => return Err(receiver()),
                };
                match set {
                    Some(at) => Ok(at),
                    None => self.font_object(messaging, Font::CONTROL),
                }
            }
            View::TextColor => {
                let set = match Self::kind(messaging, this)? {
                    Kind::Field { ink, .. } => ink.color,
                    Kind::View | Kind::Button { .. } | Kind::Switch { .. } | Kind::Slider { .. } | Kind::Bar { .. } => return Err(receiver()),
                };
                match set {
                    Some(at) => Ok(at),
                    None => self.initial_text_color(messaging),
                }
            }
            View::Set(setting) => {
                self.set_part(messaging, this, setting, value)?;
                Ok(0)
            }
        }
    }

    /// ボタン `at` の状態。
    fn toggle(messaging: &mut Messaging, at: u64) -> Result<Toggle, Stop> {
        match Self::kind(messaging, at)? {
            Kind::Button { toggle, .. } => Ok(*toggle),
            Kind::View | Kind::Field { .. } | Kind::Switch { .. } | Kind::Slider { .. } | Kind::Bar { .. } => Err(receiver()),
        }
    }

    /// `font` のオブジェクト。
    fn font_object(&mut self, messaging: &mut Messaging, font: Font) -> Result<u64, Stop> {
        if let Some(at) = app(messaging)?.fonts.get(&font) {
            return Ok(*at);
        }
        let at = self.instance(messaging, Class::Font)?;
        messaging.objects.retain(at);
        app(messaging)?.fonts.insert(font, at);
        Ok(at)
    }

    /// `at` のフォント。
    fn font_at(messaging: &mut Messaging, at: u64) -> Result<Font, Stop> {
        app(messaging)?.fonts.iter().find_map(|(font, known)| (*known == at).then_some(*font)).ok_or_else(argument)
    }

    /// 欄の初めの文字の色のオブジェクト。
    fn initial_text_color(&mut self, messaging: &mut Messaging) -> Result<u64, Stop> {
        if let Some(at) = app(messaging)?.text_color {
            return Ok(at);
        }
        let at = self.instance(messaging, Class::Color)?;
        messaging.objects.retain(at);
        let state = app(messaging)?;
        state.colors.insert(at, None);
        state.text_color = Some(at);
        Ok(at)
    }

    /// `NSFont` のメソッド。
    fn font_call(&mut self, messaging: &mut Messaging, cpu: &Cpu, method: FontMethod) -> Result<u64, Stop> {
        let this = cpu.reg(Reg::Rdi);
        let units: Vec<u16> = match method {
            FontMethod::Named => {
                if this != app(messaging)?.class(Class::Font)? {
                    return Err(receiver());
                }
                let name = self.units(messaging, cpu.reg(Reg::Rdx))?;
                // (測った名前の他と、0 以下の大きさは測っていない)
                let face = Face::named(&name).ok_or_else(argument)?;
                let size = Points::new(double(cpu, 0)?).ok_or_else(argument)?;
                return self.font_object(messaging, Font { face, size });
            }
            FontMethod::Name => Self::font_at(messaging, this)?.face.name().encode_utf16().collect(),
            FontMethod::Family => Self::font_at(messaging, this)?.face.family_name().encode_utf16().collect(),
            // (大きさは倍精度で返すので、呼ぶ側が扱う)
            FontMethod::Size => return Err(receiver()),
        };
        self.made(messaging, units)
    }

    /// `NSFontManager` のメソッド。
    fn manager(&mut self, messaging: &mut Messaging, cpu: &Cpu, method: Manager) -> Result<u64, Stop> {
        let (this, value) = (cpu.reg(Reg::Rdi), cpu.reg(Reg::Rdx));
        let state = app(messaging)?;
        let (shared, class) = (state.page.manager, state.class(Class::FontManager)?);
        if method == Manager::Shared {
            return if this == class { Ok(shared) } else { Err(receiver()) };
        }
        if this != shared {
            return Err(receiver());
        }
        let font = Self::font_at(messaging, value)?;
        if method == Manager::Traits {
            return Ok(font.face.traits());
        }
        let added = Trait::of(cpu.reg(Reg::R10)).ok_or_else(argument)?;
        self.font_object(messaging, Font { face: font.face.with(added), ..font })
    }

    /// `+[NSColor colorWithSRGBRed:green:blue:alpha:]`。
    fn srgb(&mut self, messaging: &mut Messaging, cpu: &Cpu) -> Result<u64, Stop> {
        if cpu.reg(Reg::Rdi) != app(messaging)?.class(Class::Color)? {
            return Err(receiver());
        }
        let color = Srgb::new([double(cpu, 0)?, double(cpu, 1)?, double(cpu, 2)?, double(cpu, 3)?]).ok_or_else(argument)?;
        let at = self.instance(messaging, Class::Color)?;
        app(messaging)?.colors.insert(at, Some(color));
        Ok(at)
    }

    /// 部品 `this` の持ち物を `value` にする。
    fn set_part(&mut self, messaging: &mut Messaging, this: u64, setting: Setting, value: u64) -> Result<(), Stop> {
        match setting {
            Setting::Title => {
                let units = self.units(messaging, value)?;
                match Self::kind(messaging, this)? {
                    Kind::Button { title, .. } => *title = units,
                    Kind::View | Kind::Field { .. } | Kind::Switch { .. } | Kind::Slider { .. } | Kind::Bar { .. } => return Err(receiver()),
                }
            }
            Setting::Button(setting) => {
                let screen = &mut app(messaging)?.screen;
                let done = match setting {
                    ButtonSetting::State => screen.set_state(this, value.cast_signed()),
                    ButtonSetting::Mixed => screen.allow_mixed(this, yes(value)),
                    ButtonSetting::Type => screen.restyle(this, look(value).ok_or_else(argument)?),
                    ButtonSetting::Bezel | ButtonSetting::Target | ButtonSetting::Action => match Self::kind(messaging, this)? {
                        Kind::Button { bezel, wiring, .. } => {
                            match setting {
                                ButtonSetting::Bezel => *bezel = value,
                                ButtonSetting::Target => wiring.target = value,
                                ButtonSetting::Action => wiring.action = value,
                                ButtonSetting::State | ButtonSetting::Mixed | ButtonSetting::Type => {}
                            }
                            true
                        }
                        Kind::Switch { wiring, .. } | Kind::Slider { wiring, .. } => match setting {
                            ButtonSetting::Target => {
                                wiring.target = value;
                                true
                            }
                            ButtonSetting::Action => {
                                wiring.action = value;
                                true
                            }
                            ButtonSetting::Bezel | ButtonSetting::State | ButtonSetting::Mixed | ButtonSetting::Type => false,
                        },
                        Kind::View | Kind::Field { .. } | Kind::Bar { .. } => false,
                    },
                };
                if !done {
                    return Err(receiver());
                }
            }
            Setting::Resizing => app(messaging)?.screen.views.get_mut(&this).ok_or_else(receiver)?.resizing = value,
            Setting::Field(setting) => {
                // (BOOL は下の 8 ビット)
                let on = yes(value);
                match setting {
                    FieldSetting::Font => {
                        Self::font_at(messaging, value)?;
                    }
                    // (欄は色を持つので、手放さない)
                    FieldSetting::TextColor => {
                        if !app(messaging)?.colors.contains_key(&value) {
                            return Err(argument());
                        }
                        messaging.objects.retain(value);
                    }
                    FieldSetting::Bezeled | FieldSetting::Background | FieldSetting::Editable | FieldSetting::Selectable => {}
                }
                // (打っている欄の打てる・選べるを変えた後の入力先は測っていない)
                if matches!(setting, FieldSetting::Editable | FieldSetting::Selectable) && app(messaging)?.screen.focus == Some(this) {
                    return Err(receiver());
                }
                match Self::kind(messaging, this)? {
                    Kind::Field { style, ink, .. } => match setting {
                        FieldSetting::Bezeled => style.bezeled = on,
                        FieldSetting::Background => style.background = on,
                        FieldSetting::Editable => style.editable = on,
                        FieldSetting::Selectable => *style = style.with_selectable(on),
                        FieldSetting::Font => ink.font = Some(value),
                        FieldSetting::TextColor => ink.color = Some(value),
                    },
                    Kind::View | Kind::Button { .. } | Kind::Switch { .. } | Kind::Slider { .. } | Kind::Bar { .. } => return Err(receiver()),
                }
            }
        }
        Ok(())
    }

    /// 次に送るメッセージをレジスタに置く。
    /// 鳴る時の来たタイマーがあれば、その動作を送る。
    fn ring(&mut self, messaging: &mut Messaging, cpu: &mut Cpu) -> Result<bool, Stop> {
        let now = self.host.now().nanos();
        let state = app(messaging)?;
        let Some(at) = state.timers.due(now) else { return Ok(false) };
        let Some(timer) = state.timers.get(at) else { return Ok(false) };
        state.firing = Some(at);
        send(cpu, Some(Message { receiver: timer.plan.target, selector: timer.plan.selector, argument: at }));
        Ok(true)
    }

    /// タイマー `at` の動作が戻った。
    fn rang(&mut self, messaging: &mut Messaging, at: u64) -> Result<(), Stop> {
        let now = self.host.now().nanos();
        if app(messaging)?.timers.fired(Rung { at, now }) {
            Self::let_go(messaging, at)?;
        }
        Ok(())
    }

    /// 実行ループが止めたタイマー `at` と、その相手と `userInfo` を手放す。
    fn let_go(messaging: &mut Messaging, at: u64) -> Result<(), Stop> {
        let plan = app(messaging)?.timers.get(at).ok_or_else(receiver)?.plan;
        for held in [at, plan.target, plan.info] {
            messaging.objects.autorelease(held);
        }
        Ok(())
    }

    /// タイマー `at` を実行ループに足す。
    fn schedule(messaging: &mut Messaging, at: u64) -> Result<(), Stop> {
        if app(messaging)?.timers.add(at).ok_or_else(argument)? {
            let plan = app(messaging)?.timers.get(at).ok_or_else(argument)?.plan;
            for held in [at, plan.target, plan.info] {
                messaging.objects.retain(held);
            }
        }
        Ok(())
    }

    /// `NSTimer` と `NSRunLoop` のメソッド。
    fn timer_call(&mut self, messaging: &mut Messaging, cpu: &mut Cpu, method: TimerMethod) -> Result<(), Stop> {
        let (this, value, fourth) = (cpu.reg(Reg::Rdi), cpu.reg(Reg::Rdx), cpu.reg(Reg::R10));
        let answer = match method {
            TimerMethod::Make | TimerMethod::Schedule => {
                if this != app(messaging)?.class(Class::Timer)? {
                    return Err(receiver());
                }
                let (info, repeats) = (cpu.reg(Reg::R8), yes(cpu.reg(Reg::R9)));
                let interval = timers::interval(double(cpu, 0)?).ok_or_else(argument)?;
                let now = self.host.now().nanos();
                let at = self.instance(messaging, Class::Timer)?;
                app(messaging)?.timers.make(Making { at, interval, info, target: value, selector: fourth, repeats, now });
                if method == TimerMethod::Schedule {
                    Self::schedule(messaging, at)?;
                }
                at
            }
            TimerMethod::MainLoop => {
                if this != app(messaging)?.class(Class::RunLoop)? {
                    return Err(receiver());
                }
                app(messaging)?.page.run_loop
            }
            TimerMethod::Add => {
                let state = app(messaging)?;
                // (測ったモードは、既定と共通の二つ)
                if this != state.page.run_loop || !state.page.modes.contains(&fourth) {
                    return Err(receiver());
                }
                Self::schedule(messaging, value)?;
                0
            }
            TimerMethod::IsValid => u64::from(app(messaging)?.timers.get(this).ok_or_else(receiver)?.valid()),
            TimerMethod::Interval => {
                let seconds = app(messaging)?.timers.get(this).ok_or_else(receiver)?.seconds();
                return return_double(cpu, seconds.to_bits());
            }
            // (止めたタイマーの `userInfo` は測っていない)
            TimerMethod::UserInfo => app(messaging)?.timers.get(this).filter(|timer| timer.valid()).ok_or_else(receiver)?.plan.info,
            TimerMethod::Invalidate => {
                if app(messaging)?.timers.invalidate(this).ok_or_else(receiver)? {
                    Self::let_go(messaging, this)?;
                }
                0
            }
        };
        cpu.set_reg(Reg::Rax, answer);
        Ok(())
    }

    /// `queued` を送るメッセージ。相手の無い動作を受けるものが無ければ `None` (何も起きない)。
    ///
    /// 応答の連なりは、窓の入力先から窓まで、`NSApp`、そのデリゲートの順 (macOS の記録 `guest/mac/golden/appkit-chain.stdout`)。
    fn receiving(&mut self, messaging: &mut Messaging, queued: Queued) -> Result<Option<Message>, Stop> {
        let (selector, sender) = match queued {
            Queued::Message(message) => return Ok(Some(message)),
            Queued::Chain { selector, sender } => (selector, sender),
        };
        let name = self.string(selector, SELECTOR_MOST)?;
        let state = app(messaging)?;
        let mut chain = state.screen.chain(sender);
        chain.extend([state.page.shared, state.delegate]);
        for receiver in chain {
            if self.responds(messaging, receiver, &name)? {
                return Ok(Some(Message { receiver, selector, argument: sender }));
            }
        }
        Ok(None)
    }

    fn next_message(&mut self, messaging: &mut Messaging, cpu: &mut Cpu, next: Next) -> Result<(), Stop> {
        if cpu.reg(Reg::Rdi) != app(messaging)?.page.shared {
            return Err(receiver());
        }
        // (直前に送ったものの答え)
        let mut told = yes(cpu.reg(Reg::Rdx));
        loop {
            let state = app(messaging)?;
            let (delegate, shared, note) = (state.delegate, state.page.shared, state.page.note);
            let selectors = state.page.selectors;
            let notice = match next {
                Next::Terminate => state.lifecycle.terminate(),
                Next::Run => state.lifecycle.run(told),
                Next::Launch => state.lifecycle.launch(),
            };
            told = false;
            if let Some(fired) = app(messaging)?.firing.take() {
                self.rang(messaging, fired)?;
            }
            let Some(notice) = notice else {
                if next != Next::Run {
                    send(cpu, None);
                    return Ok(());
                }
                // (`run` は起動の後は操作を待つ。操作する呼ぶ側がいなければ、送ってくるものは無い)
                loop {
                    while let Some(queued) = app(messaging)?.pressed.pop_front() {
                        if let Some(message) = self.receiving(messaging, queued)? {
                            send(cpu, Some(message));
                            return Ok(());
                        }
                    }
                    if self.ring(messaging, cpu)? {
                        return Ok(());
                    }
                    let state = app(messaging)?;
                    if state.interactive {
                        return Err(Stop::Wait);
                    }
                    // (操作する呼ぶ側がいなければ、次に起きるのはタイマーだけ)
                    let until = state.timers.deadline().ok_or_else(|| unhandled(end::Messaging::Events))?;
                    self.host.sleep_until(Instant::from_nanos(until));
                };
            };
            // (`applicationShouldTerminate:` の答えに従う動きは測っていない)
            if next == Next::Terminate && self.responds(messaging, delegate, b"applicationShouldTerminate:")? {
                return Err(unhandled(end::Messaging::Framework(end::Name::new(b"applicationShouldTerminate:"))));
            }
            let found = selectors.iter().find(|(known, _, _)| *known == notice);
            let Some((_, name, selector)) = found else { return Err(Stop::End(crate::end::state("知らせのセレクタが表に無い"))) };
            let selector = *selector;
            let (target, argument) = match notice {
                Notice::Terminate => (shared, 0),
                Notice::AskAfterLastWindow => (delegate, shared),
                Notice::WillFinishLaunching | Notice::DidFinishLaunching | Notice::WillTerminate => (delegate, note),
            };
            if notice == Notice::Terminate || self.responds(messaging, delegate, name)? {
                send(cpu, Some(Message { receiver: target, selector, argument }));
                return Ok(());
            }
        }
    }
}
