//! ポインタとボタンとキー。

use sake_geom::Point;
use sake_geom::Size;

use super::focus::Focus;
use super::crossing::Mode;
use super::grab::{Source, Wants};
use super::id::WindowId;
use super::window::{EventMask, mask};
use crate::keyboard::{Motion, Press, Stroke};
use super::xinput::events::{self, MOTION, Record};
use super::{Client, ROOT, Server, Unsupported};

mod button;

/// ボタン `button` を押している間の状態の旗。旗があるのは 1 から 5 まで。
const fn held(button: u8) -> u16 {
    match button {
        1 => 0x100,
        2 => 0x200,
        3 => 0x400,
        4 => 0x800,
        5 => 0x1000,
        _ => 0,
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Pointer {
    pub(super) at: Point<i32>,
    /// 画面に送った最後の時刻からの、接続の中の位置。
    pub(super) within: WindowId,
    /// 入力の装置が最後に指した位置。`WarpPointer` では動かない (XInput の XTEST の装置の軸の値)。
    pub(super) touched: Point<i32>,
    /// 押しているボタン。
    pub(super) down: Option<u8>,
}

impl Pointer {
    /// Xorg は画面の中央から始める。
    pub(super) fn centre(screen: Size<u16>) -> Pointer {
        let centre = Point { x: i32::from(screen.width / 2), y: i32::from(screen.height / 2) };
        Pointer { at: centre, within: ROOT, touched: centre, down: None }
    }
}

/// 入力を出す装置。
#[derive(Clone, Copy)]
pub(super) enum Device {
    Pointer,
    Keyboard,
}

impl Server {
    /// 根から `target` までの並び。
    fn path(&self, target: WindowId) -> Vec<WindowId> {
        let mut path = self.windows.lineage(target);
        path.reverse();
        path
    }

    /// 装置 `sides` (受ける装置, 出した装置) の、今の位置の出来事の欄。窓と子は届ける時に入れる。
    const fn record(&self, kind: u16, (device, source): (u16, u16), detail: u8, state: u16) -> Record {
        Record { kind, device, source, detail, event: ROOT, child: None, state, at: self.pointer.at, valuators: None }
    }

    /// 動きの知らせを間引くと選んだウィンドウでは、出来事を起こせない。
    fn hinted(&self, target: WindowId) -> Result<(), Unsupported> {
        for id in self.windows.lineage(target) {
            if self.windows.get(id).is_some_and(|window| window.selects(mask::MOTION_HINT)) {
                return Err(Unsupported::Event(6));
            }
        }
        Ok(())
    }

    /// ポインタを `at` に置いて、出入りと動きを知らせる。`WarpPointer` は同じ所へ置いても動きを知らせる。
    pub(super) fn move_pointer(&mut self, at: Point<i32>, origin: Origin) -> Result<(), Unsupported> {
        let target = self.windows.at(at);
        self.hinted(target)?;
        let source = match origin {
            Origin::Device => events::XTEST_POINTER,
            Origin::Warp => events::POINTER,
        };
        if origin == Origin::Device {
            self.slave_motion(at);
        }
        self.pointer.at = at;
        self.retarget(Mode::Normal, source);
        self.grabbable(Device::Pointer, target, mask::MOTION, (6, 0), 0);
        Ok(())
    }

    /// 装置の動きは、画面のポインタが動く前の位置で届く。軸の値は行き先。
    fn slave_motion(&mut self, to: Point<i32>) {
        let from = self.windows.at(self.pointer.at);
        let Some((event, child)) = self.receiver(from, EventMask::default(), Some((events::XTEST_POINTER, MOTION)), None) else { return };
        let reached = Reached { event, child, clients: self.xi_listeners(event, events::XTEST_POINTER, MOTION) };
        let record = self.record(MOTION, (events::XTEST_POINTER, events::XTEST_POINTER), 0, 0);
        self.xi_deliver(&reached, Record { valuators: Some(to), ..record });
    }

    /// `stroke` のキーを打つ。入力の焦点は PointerRoot なので、ポインタのある所のウィンドウが受ける (キーボードを掴んでいれば
    /// 掴みの決まりで受ける)。`time` は出来事の時刻 (ミリ秒)。
    pub fn type_stroke(&mut self, stroke: Stroke, time: u32) {
        self.time = time;
        self.xi_switch(events::KEYBOARD);
        for Press { motion, code, state } in stroke.presses() {
            self.key(motion, code, state);
            self.xkb_key(motion, code);
        }
    }

    fn key(&mut self, motion: Motion, code: u8, state: u16) {
        let (number, events) = match motion {
            Motion::Down => (2, mask::KEY_PRESS),
            Motion::Up => (3, mask::KEY_RELEASE),
        };
        let source = self.windows.at(self.pointer.at);
        // 装置の鍵盤の出来事は先に届く。装置の焦点は `SetInputFocus` では動かず PointerRoot のまま。
        let slave = (events::XTEST_KEYBOARD, u16::from(number));
        if let Some((event, child)) = self.receiver(source, EventMask::default(), Some(slave), None) {
            let reached = Reached { event, child, clients: self.xi_listeners(event, slave.0, slave.1) };
            self.xi_deliver(&reached, self.record(slave.1, (slave.0, slave.0), code, state));
        }
        if motion == Motion::Down
            && self.grabs.keyboard.is_none()
            && let Some(grab) = self.passive(Source::Key, &self.key_path(source), (code, state))
        {
            let from = self.focus.at;
            self.focus_change(from, Focus::Window(grab.window), Mode::Grab);
            self.grabs.keyboard = Some(grab);
            self.grabs.until_release = Some(code);
            let child = self.child_towards(grab.window, source);
            self.pointer_event(grab.client, (number, code), Delivery { event: grab.window, child, state });
            return;
        }
        self.grabbable(Device::Keyboard, source, events, (number, code), state);
        if motion == Motion::Up && self.grabs.until_release == Some(code) {
            self.release_keyboard();
        }
    }

    /// `source` のあるところで起きた入力の出来事 `code` を届ける。`device` が掴まれていれば、掴みの決まりで掴んだ接続にだけ届ける
    /// (Xorg の `DeliverGrabbedEvent`)。中核の掴みの間は XInput2 の選びに届けない。
    fn grabbable(&mut self, device: Device, source: WindowId, events: EventMask, code: (u8, u8), state: u16) {
        let (held, master, slave) = match device {
            Device::Pointer => (self.grabs.pointer, events::POINTER, events::XTEST_POINTER),
            Device::Keyboard => (self.grabs.keyboard, events::KEYBOARD, events::XTEST_KEYBOARD),
        };
        let receiver = |server: &Server, xi: Option<(u16, u16)>| match device {
            Device::Pointer => server.receiver(source, events, xi, None),
            Device::Keyboard => server.key_receiver(source, events, xi),
        };
        let Some(grab) = held else {
            let kind = u16::from(code.0);
            if let Some((event, child)) = receiver(self, Some((master, kind))) {
                let chosen = self.xi_listeners(event, master, kind);
                if chosen.is_empty() {
                    for client in self.listeners(event, events) {
                        self.pointer_event(client, code, Delivery { event, child, state });
                    }
                } else {
                    // 装置の動きでない動き (`WarpPointer`) の出どころは、中核の装置自身。
                    let from = if kind == MOTION && self.pointer.touched != self.pointer.at { master } else { slave };
                    let record = self.record(kind, (master, from), code.1, state);
                    let valuators = (kind == MOTION).then_some(self.pointer.at);
                    self.xi_deliver(&Reached { event, child, clients: chosen }, Record { valuators, ..record });
                }
            }
            return;
        };
        match grab.wants {
            Wants::Core(taken) => {
                let own = receiver(self, None).filter(|&(event, _)| grab.owner_events && self.listeners(event, events).contains(&grab.client));
                let chosen = taken.intersects(events).then(|| (grab.window, self.child_towards(grab.window, source)));
                if let Some((event, child)) = own.or(chosen) {
                    self.pointer_event(grab.client, code, Delivery { event, child, state });
                }
            }
            Wants::Xi(taken) => {
                let kind = u16::from(code.0);
                // `owner_events` なら、接続が自分で選んだウィンドウに、選んだ種類の出来事で届ける。
                let own = grab.owner_events.then(|| receiver(self, Some((master, kind)))).flatten();
                let xi = own.filter(|&(event, _)| self.xi_listeners(event, master, kind).contains(&grab.client));
                let core = own.filter(|&(event, _)| self.listeners(event, events).contains(&grab.client));
                let chosen = taken.has(kind).then(|| (grab.window, self.child_towards(grab.window, source)));
                if let (None, Some((event, child))) = (xi, core) {
                    self.pointer_event(grab.client, code, Delivery { event, child, state });
                } else if let Some((event, child)) = xi.or(chosen) {
                    let from = if kind == MOTION && self.pointer.touched != self.pointer.at { master } else { slave };
                    let record = self.record(kind, (master, from), code.1, state);
                    let valuators = (kind == MOTION).then_some(self.pointer.at);
                    self.xi_deliver(&Reached { event, child, clients: vec![grab.client] }, Record { valuators, ..record });
                }
            }
        }
    }

    /// キーの受け身の掴みを調べる順: 根から焦点まで、焦点の中にポインタがあればその下も。
    fn key_path(&self, source: WindowId) -> Vec<WindowId> {
        match self.focus.at {
            Focus::Nothing => Vec::new(),
            Focus::PointerRoot => self.path(source),
            Focus::Window(focus) => self.path(if self.focused(source) { source } else { focus }),
        }
    }

    /// キーの出来事の届け先。焦点の中で起きれば焦点まで上へ伝わり、外で起きれば焦点のウィンドウに届く (Xorg の
    /// `DeliverFocusedEvent`)。
    fn key_receiver(&self, source: WindowId, events: EventMask, xi: Option<(u16, u16)>) -> Option<(WindowId, Option<WindowId>)> {
        let focus = match self.focus.at {
            Focus::Nothing => return None,
            Focus::PointerRoot => return self.receiver(source, events, xi, None),
            Focus::Window(focus) => focus,
        };
        let inside = self.focused(source).then(|| self.receiver(source, events, xi, Some(focus))).flatten();
        inside.or_else(|| self.selected(focus, events, xi).then(|| (focus, self.child_towards(focus, source))))
    }

    /// `window` が中核の `events` か XInput2 の `xi` (装置, 種類) を選ばれているか。
    fn selected(&self, window: WindowId, events: EventMask, xi: Option<(u16, u16)>) -> bool {
        let core = self.windows.get(window).is_some_and(|found| found.selects(events));
        core || xi.is_some_and(|(device, kind)| !self.xi_listeners(window, device, kind).is_empty())
    }

    /// `source` から上へ (`last` まで)、[`Server::selected`] の最初のウィンドウと、そこから `source` への道の子。
    fn receiver(&self, source: WindowId, events: EventMask, xi: Option<(u16, u16)>, last: Option<WindowId>) -> Option<(WindowId, Option<WindowId>)> {
        let mut child = None;
        for id in self.windows.lineage(source) {
            let window = self.windows.get(id)?;
            if self.selected(id, events, xi) {
                return Some((id, child));
            }
            if window.do_not_propagate.intersects(events) || last == Some(id) {
                return None;
            }
            child = Some(id);
        }
        None
    }

    /// `MotionNotify`・`ButtonPress`・`ButtonRelease` の一つ。
    fn pointer_event(&mut self, client: Client, (code, detail): (u8, u8), delivery: Delivery) {
        let at = self.pointer.at;
        let origin = self.windows.origin(delivery.event);
        let time = self.time;
        self.event(client, code, detail, |out| {
            out.u32(time)
                .u32(ROOT.0)
                .u32(delivery.event.0)
                .u32(WindowId::or_none(delivery.child))
                .i16(at.x)
                .i16(at.y)
                .i16(at.x.saturating_sub(origin.x))
                .i16(at.y.saturating_sub(origin.y))
                .u16(delivery.state)
                .u8(1)
        });
    }
}

/// ポインタを動かしたもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Origin {
    /// 入力の装置。
    Device,
    /// `WarpPointer`。
    Warp,
}

/// 出来事の届く先。
pub(super) struct Reached {
    pub(super) event: WindowId,
    pub(super) child: Option<WindowId>,
    pub(super) clients: Vec<Client>,
}

/// ボタンとキーの出来事の届け先。
#[derive(Clone, Copy)]
struct Delivery {
    event: WindowId,
    child: Option<WindowId>,
    state: u16,
}
