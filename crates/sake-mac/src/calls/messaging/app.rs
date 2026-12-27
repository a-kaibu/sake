//! AppKit のメソッド。知らせる順番と窓と部品の状態は `sake_mac_core::appkit` が持ち、ここはゲストの引数を読んで答える。
//!
//! どのメソッドも、作り方を測ったクラスそのもののオブジェクトだけが受ける (下のクラスは名前を付けて止まる)。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use std::collections::VecDeque;

use sake_mac_core::appkit::library::{AppKit, Application, Class, Flag};
use sake_mac_core::appkit::timers::Timers;
use sake_mac_core::appkit::fonts::{Font, Srgb};
use sake_mac_core::appkit::views::{Alert, Action, Kind, Look, Pressed, Refused, Screen, Target, Toggle};
use sake_mac_core::appkit::{Lifecycle, scene};
use sake_ordered::BTreeMap;
use sake_process::input::Input;
use sake_scene::Scene;
use sake_x64::{Cpu, Reg};

mod alert;
mod combo;
mod tabs;
mod dispatch;
mod range;
mod run_loop;
mod text_style;
mod timer;
mod view;
mod window;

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
    /// 番地から `NSAlert`。
    alerts: BTreeMap<u64, Alert>,
    /// 答えのブロックを呼んだシートの窓。次に `run` が聞くのは、ブロックが戻った後。
    answering: Option<u64>,
}

/// 操作で送ることになったもの。
#[derive(Clone, Copy, Debug)]
enum Queued {
    /// 相手の決まったメッセージ。
    Message(Message),
    /// 相手の無い動作。応答の連なりを辿って受けるものに送る。
    Chain { selector: u64, sender: u64 },
    /// 窓のシートのボタンの答え。
    Answer { window: u64, code: u64 },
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
        Self { page: page.clone(), delegate: 0, lifecycle: Lifecycle::new(), screen: Screen::default(), arrays: BTreeMap::new(), fonts: BTreeMap::new(), colors: BTreeMap::new(), text_color: None, interactive: false, pressed: VecDeque::new(), timers: Timers::default(), firing: None, alerts: BTreeMap::new(), answering: None }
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
            Pressed::Send { target: Target(receiver), action: Action(selector), sender } => {
                let message = self.message(receiver, selector, sender);
                self.pressed.push_back(Queued::Message(message));
            }
            Pressed::Answer { window, code } => self.pressed.push_back(Queued::Answer { window, code }),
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

    /// `receiver` に `selector` を `argument` を付けて送る呼び出し。
    const fn message(&self, receiver: u64, selector: u64, argument: u64) -> Message {
        Message { function: self.page.send, receiver, selector, argument }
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
        self.alerts.remove(&at);
        self.screen.tab_items.remove(&at);
        Ok(())
    }
}

/// 次に呼ぶもの: メッセージか、ブロックの本体。
#[derive(Clone, Copy, Debug)]
struct Message {
    /// 呼ぶ関数 (`objc_msgSend` かブロックの本体)。
    function: u64,
    receiver: u64,
    selector: u64,
    argument: u64,
}

const fn send(cpu: &mut Cpu, message: Option<Message>) {
    if let Some(Message { function, receiver, selector, argument }) = message {
        cpu.set_reg(Reg::R11, function);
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
        (Flag::Enabled, Kind::Field { .. } | Kind::Button { .. } | Kind::Combo { .. }) => Ok(true),
        (Flag::Editable | Flag::Selectable, Kind::Combo { list, .. }) => Ok(list.editable),
        (Flag::Editable, Kind::Field { style, .. }) => Ok(style.editable),
        (Flag::Selectable, Kind::Field { style, .. }) => Ok(style.selectable()),
        (Flag::Bezeled, Kind::Field { style, .. }) => Ok(style.bezeled),
        // (`isFlipped` を測ったのは素の部品だけで、スイッチの真偽は測っていない)
        (Flag::Flipped, Kind::View) => Ok(false),
        (Flag::Flipped, Kind::Field { .. } | Kind::Button { .. }) | (Flag::Enabled, Kind::View) | (Flag::Editable | Flag::Selectable | Flag::Bezeled, Kind::View | Kind::Button { .. }) | (Flag::Flipped | Flag::Bezeled, Kind::Combo { .. }) | (_, Kind::Box { .. } | Kind::Scroll { .. } | Kind::Tabs { .. } | Kind::Switch { .. } | Kind::Slider { .. } | Kind::Bar { .. } | Kind::Level { .. }) => Err(receiver()),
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
}
