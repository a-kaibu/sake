//! ポインタとボタンとキー。

use sake_geom::Point;
use sake_geom::Size;

use super::focus::Focus;
use super::crossing::{Crossing, Mode};
use super::grab::{Held, Source};
use super::id::WindowId;
use super::window::{EventMask, mask};
use crate::keyboard::{Motion, Press, Stroke};
use super::{Client, ROOT, Server, Unsupported};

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
}

impl Pointer {
    /// Xorg は画面の中央から始める。
    pub(super) fn centre(screen: Size<u16>) -> Pointer {
        let centre = Point { x: i32::from(screen.width / 2), y: i32::from(screen.height / 2) };
        Pointer { at: centre, within: ROOT, touched: centre }
    }
}

/// 入力を出す装置。
#[derive(Clone, Copy)]
enum Device {
    Pointer,
    Keyboard,
}

impl Server {
    /// ポインタを `at` に動かして、左のボタンを押して離す。`time` は出来事の時刻 (ミリ秒)。
    ///
    /// 根から `target` までの並び。
    fn path(&self, target: WindowId) -> Vec<WindowId> {
        let mut path = self.windows.lineage(target);
        path.reverse();
        path
    }

    /// 受け身の掴みを働かせて押し、離して放す。押したことは掴んだウィンドウに届く。
    fn click_passively(&mut self, grab: Held, target: WindowId, button: u8) {
        self.cross(target, grab.window, Crossing { mode: Mode::Grab, state: held(button) });
        self.grabs.pointer = Some(grab);
        let child = self.child_towards(grab.window, target);
        self.pointer_event(grab.client, (4, button), Delivery { event: grab.window, child, state: 0 });
        self.grabbable(Device::Pointer, target, mask::BUTTON_RELEASE, (5, button), held(button));
        self.release_pointer();
    }

    /// 動きの知らせを間引くと選んだウィンドウ (PointerMotionHint) があれば、出来事を起こせないので [`Unsupported`] で止め、
    /// 何も送らない。
    pub fn click(&mut self, at: Point<i32>, time: u32) -> Result<(), Unsupported> {
        let target = self.windows.at(at);
        self.hinted(target)?;
        self.time = time;
        self.pointer.touched = at;
        if at != self.pointer.at {
            self.move_pointer(at)?;
        }
        // 左のボタンを割り当てから外していれば、押しても何も起きない。
        let button = self.controls.buttons.first();
        if button == 0 {
            return Ok(());
        }
        // 掴んでいる間は、押しても新しく掴まない。
        if self.grabs.pointer.is_none()
            && let Some(grab) = self.passive(Source::Button, &self.path(target), (button, 0))
        {
            self.click_passively(grab, target, button);
            return Ok(());
        }
        if self.grabs.pointer.is_some() {
            self.grabbable(Device::Pointer, target, mask::BUTTON_PRESS, (4, button), 0);
            self.grabbable(Device::Pointer, target, mask::BUTTON_RELEASE, (5, button), held(button));
            return Ok(());
        }
        let Some((event, child)) = self.receiver(target, mask::BUTTON_PRESS, None) else { return Ok(()) };
        // 押している間は、押した接続が押したウィンドウを掴む。離したことは、その接続が選んでいれば送る。
        for client in self.listeners(event, mask::BUTTON_PRESS) {
            self.pointer_event(client, (4, button), Delivery { event, child, state: 0 });
            // 掴みの始めと終わりには、ポインタが掴んだウィンドウへ移って戻ったのと同じ出入りを知らせる。
            self.cross(target, event, Crossing { mode: Mode::Grab, state: held(button) });
            if self.listeners(event, mask::BUTTON_RELEASE).contains(&client) {
                self.pointer_event(client, (5, button), Delivery { event, child, state: held(button) });
            }
            self.cross(event, target, Crossing { mode: Mode::Ungrab, state: 0 });
        }
        Ok(())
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
    pub(super) fn move_pointer(&mut self, at: Point<i32>) -> Result<(), Unsupported> {
        let target = self.windows.at(at);
        self.hinted(target)?;
        self.pointer.at = at;
        self.retarget(Mode::Normal);
        self.grabbable(Device::Pointer, target, mask::MOTION, (6, 0), 0);
        Ok(())
    }

    /// `stroke` のキーを打つ。入力の焦点は PointerRoot なので、ポインタのある所のウィンドウが受ける (キーボードを掴んでいれば
    /// 掴みの決まりで受ける)。`time` は出来事の時刻 (ミリ秒)。
    pub fn type_stroke(&mut self, stroke: Stroke, time: u32) {
        self.time = time;
        for Press { motion, code, state } in stroke.presses() {
            self.key(motion, code, state);
        }
    }

    fn key(&mut self, motion: Motion, code: u8, state: u16) {
        let (number, events) = match motion {
            Motion::Down => (2, mask::KEY_PRESS),
            Motion::Up => (3, mask::KEY_RELEASE),
        };
        let source = self.windows.at(self.pointer.at);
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
    /// (Xorg の `DeliverGrabbedEvent`)。
    fn grabbable(&mut self, device: Device, source: WindowId, events: EventMask, code: (u8, u8), state: u16) {
        let held = match device {
            Device::Pointer => self.grabs.pointer,
            Device::Keyboard => self.grabs.keyboard,
        };
        let receiver = |server: &Server| match device {
            Device::Pointer => server.receiver(source, events, None),
            Device::Keyboard => server.key_receiver(source, events),
        };
        let Some(grab) = held else {
            if let Some((event, child)) = receiver(self) {
                for client in self.listeners(event, events) {
                    self.pointer_event(client, code, Delivery { event, child, state });
                }
            }
            return;
        };
        let own = receiver(self).filter(|&(event, _)| grab.owner_events && self.listeners(event, events).contains(&grab.client));
        let chosen = grab.events.intersects(events).then(|| (grab.window, self.child_towards(grab.window, source)));
        if let Some((event, child)) = own.or(chosen) {
            self.pointer_event(grab.client, code, Delivery { event, child, state });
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
    fn key_receiver(&self, source: WindowId, events: EventMask) -> Option<(WindowId, Option<WindowId>)> {
        let focus = match self.focus.at {
            Focus::Nothing => return None,
            Focus::PointerRoot => return self.receiver(source, events, None),
            Focus::Window(focus) => focus,
        };
        let inside = self.focused(source).then(|| self.receiver(source, events, Some(focus))).flatten();
        inside.or_else(|| self.windows.get(focus).is_some_and(|window| window.selects(events)).then(|| (focus, self.child_towards(focus, source))))
    }

    /// `source` から上へ (`last` まで)、`events` を選んだ最初のウィンドウと、そこから `source` への道の子。
    fn receiver(&self, source: WindowId, events: EventMask, last: Option<WindowId>) -> Option<(WindowId, Option<WindowId>)> {
        let mut child = None;
        for id in self.windows.lineage(source) {
            let window = self.windows.get(id)?;
            if window.selects(events) {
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

/// ボタンとキーの出来事の届け先。
#[derive(Clone, Copy)]
struct Delivery {
    event: WindowId,
    child: Option<WindowId>,
    state: u16,
}
