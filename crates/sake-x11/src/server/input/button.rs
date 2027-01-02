//! ボタンを押して離す。装置の出来事を中核の装置の前に送り、暗黙の掴みを作る。

use sake_geom::Point;

use crate::keyboard::Motion;
use super::{Delivery, Device, Origin, Reached, held};
use crate::server::crossing::{Crossing, Mode};
use crate::server::grab::Source;
use crate::server::window::{EventMask, mask};
use crate::server::xinput::events::{self, BUTTON_PRESS, BUTTON_RELEASE};
use crate::server::{Server, Unsupported, WindowId};

impl Server {
    /// ポインタを `at` に動かして、左のボタンを押して離す。`time` は出来事の時刻 (ミリ秒)。
    ///
    /// 動きの知らせを間引くと選んだウィンドウ (PointerMotionHint) があれば、出来事を起こせないので [`Unsupported`] で止め、
    /// 何も送らない。
    pub fn click(&mut self, at: Point<i32>, time: u32) -> Result<(), Unsupported> {
        let target = self.windows.at(at);
        self.hinted(target)?;
        self.time = time;
        self.pointer.touched = at;
        self.xi_switch(events::POINTER);
        if at != self.pointer.at {
            self.move_pointer(at, Origin::Device)?;
        }
        // 左のボタンを割り当てから外していれば、押しても何も起きない。
        let button = self.controls.buttons.first();
        if button == 0 {
            return Ok(());
        }
        // 装置の出来事は、中核の装置の前に、押しと離しのそれぞれで送る。
        let slave = self.slave_press(target, button);
        // Xvfb は、ボタンの状態を装置の出来事と中核の出来事のそれぞれで知らせる。
        self.xkb_buttons(Motion::Down, button, held(button));
        let pressed = self.press(target, button);
        self.xkb_buttons_again(Motion::Down, button);
        self.slave_release(target, button, slave);
        self.xkb_buttons(Motion::Up, button, 0);
        self.release(pressed, target, button);
        self.xkb_buttons_again(Motion::Up, button);
        Ok(())
    }

    /// 装置のボタンを押す。選んだ接続があれば、装置を暗黙に掴む。
    fn slave_press(&mut self, target: WindowId, button: u8) -> Option<Reached> {
        let (event, child) = self.receiver(target, EventMask::default(), Some((events::XTEST_POINTER, BUTTON_PRESS)), None)?;
        let reached = Reached { event, child, clients: self.xi_listeners(event, events::XTEST_POINTER, BUTTON_PRESS) };
        self.xi_deliver(&reached, self.record(BUTTON_PRESS, (events::XTEST_POINTER, events::XTEST_POINTER), button, 0));
        self.pointer.down = Some(button);
        self.xi_cross(target, event, Crossing::grab(Mode::Grab, events::XTEST_POINTER));
        self.pointer.down = None;
        Some(reached)
    }

    fn slave_release(&mut self, target: WindowId, button: u8, slave: Option<Reached>) {
        let Some(reached) = slave else { return };
        let selecting = self.xi_listeners(reached.event, events::XTEST_POINTER, BUTTON_RELEASE);
        let released = Reached { clients: reached.clients.into_iter().filter(|client| selecting.contains(client)).collect(), ..reached };
        self.pointer.down = Some(button);
        self.xi_deliver(&released, self.record(BUTTON_RELEASE, (events::XTEST_POINTER, events::XTEST_POINTER), button, 0));
        self.pointer.down = None;
        self.xi_cross(released.event, target, Crossing::grab(Mode::Ungrab, events::XTEST_POINTER));
    }

    /// 中核のポインタのボタンを押す。
    fn press(&mut self, target: WindowId, button: u8) -> Pressed {
        // 掴んでいる間は、押しても新しく掴まない。
        if self.grabs.pointer.is_some() {
            self.grabbable(Device::Pointer, target, mask::BUTTON_PRESS, (4, button), 0);
            return Pressed::Active;
        }
        if let Some(grab) = self.passive(Source::Button, &self.path(target), (button, 0)) {
            // 受け身の掴みを働かせる。押したことは掴んだウィンドウに届く。
            self.pointer.down = Some(button);
            self.cross(target, grab.window, Crossing { mode: Mode::Grab, state: held(button), source: events::POINTER, only: None });
            self.pointer.down = None;
            self.grabs.pointer = Some(grab);
            let child = self.child_towards(grab.window, target);
            self.pointer_event(grab.client, (4, button), Delivery { event: grab.window, child, state: 0 });
            return Pressed::Passive;
        }
        let xi = Some((events::POINTER, BUTTON_PRESS));
        let Some((event, child)) = self.receiver(target, mask::BUTTON_PRESS, xi, None) else { return Pressed::Nothing };
        let chosen = self.xi_listeners(event, events::POINTER, BUTTON_PRESS);
        // 押している間は、押した接続が押したウィンドウを掴む。XInput2 で受けた接続は XInput2 の掴みになる。
        let grabbed = if chosen.is_empty() {
            let clients = self.listeners(event, mask::BUTTON_PRESS);
            for &client in &clients {
                self.pointer_event(client, (4, button), Delivery { event, child, state: 0 });
            }
            Reached { event, child, clients }
        } else {
            let reached = Reached { event, child, clients: chosen };
            self.xi_deliver(&reached, self.record(BUTTON_PRESS, (events::POINTER, events::XTEST_POINTER), button, 0));
            reached
        };
        let only = (!self.xi_listeners(event, events::POINTER, BUTTON_PRESS).is_empty()).then_some(event);
        // 掴みの始めと終わりには、ポインタが掴んだウィンドウへ移って戻ったのと同じ出入りを知らせる。
        self.pointer.down = Some(button);
        self.cross(target, event, Crossing { mode: Mode::Grab, state: held(button), source: events::POINTER, only });
        self.pointer.down = None;
        Pressed::Implicit { reached: grabbed, xi: only }
    }

    /// 中核のポインタのボタンを離す。
    fn release(&mut self, pressed: Pressed, target: WindowId, button: u8) {
        match pressed {
            Pressed::Nothing => {}
            Pressed::Active | Pressed::Passive => {
                self.pointer.down = Some(button);
                self.grabbable(Device::Pointer, target, mask::BUTTON_RELEASE, (5, button), held(button));
                self.pointer.down = None;
                if matches!(pressed, Pressed::Passive) {
                    self.release_pointer();
                }
            }
            Pressed::Implicit { reached, xi } => {
                self.pointer.down = Some(button);
                if xi.is_some() {
                    let selecting = self.xi_listeners(reached.event, events::POINTER, BUTTON_RELEASE);
                    let released = Reached { clients: reached.clients.iter().copied().filter(|client| selecting.contains(client)).collect(), ..reached };
                    self.xi_deliver(&released, self.record(BUTTON_RELEASE, (events::POINTER, events::XTEST_POINTER), button, 0));
                } else {
                    let selecting = self.listeners(reached.event, mask::BUTTON_RELEASE);
                    for &client in reached.clients.iter().filter(|client| selecting.contains(client)) {
                        self.pointer_event(client, (5, button), Delivery { event: reached.event, child: reached.child, state: held(button) });
                    }
                }
                self.pointer.down = None;
                self.cross(reached.event, target, Crossing { mode: Mode::Ungrab, state: 0, source: events::POINTER, only: xi });
            }
        }
    }
}

/// 押した後の掴み。
enum Pressed {
    Nothing,
    /// 前からの能動の掴み。
    Active,
    /// この押しで働いた受け身の掴み。
    Passive,
    /// 暗黙の掴み。`xi` は XInput2 の掴みなら掴んだウィンドウ。
    Implicit { reached: Reached, xi: Option<WindowId> },
}
