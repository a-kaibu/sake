//! ポインタとキーボードの能動の掴み (`GrabPointer`・`UngrabPointer`・`GrabKeyboard`・`UngrabKeyboard`)。順と答えは Xorg の
//! `dix/events.c` に合わせる。

pub(super) use self::passive::{Source, allow_events};

use self::passive::Passive;
use super::focus::Focus;
use super::crossing::{Crossing, Mode};
use super::id::WindowId;
use super::xinput::events::POINTER;
use super::selection::later;
use super::window::{EventMask, mask};
use super::xinput::XiMask;
use super::input::Device;
use super::{Client, Code, Fail, Server, Unsupported};
use crate::wire::Fields;

mod passive;

/// ポインタの掴みで選べる旗 (`PointerGrabMask`)。
const POINTER_EVENTS: EventMask = EventMask(0x7FFC);
/// `GrabSuccess`。
const SUCCESS: u8 = 0;
/// `AlreadyGrabbed`。
const ALREADY_GRABBED: u8 = 1;
/// `GrabInvalidTime`。
const INVALID_TIME: u8 = 2;
/// `GrabNotViewable`。
const NOT_VIEWABLE: u8 = 3;

/// 掴み。
#[derive(Clone, Copy, Debug)]
pub(super) struct Held {
    pub(super) client: Client,
    pub(super) window: WindowId,
    /// 掴んだ接続が選んでいるウィンドウには、そのまま届ける。
    pub(super) owner_events: bool,
    /// 掴んだウィンドウで受ける出来事。
    pub(super) wants: Wants,
}

/// 掴みで受ける出来事。中核の掴みは中核の出来事を、`XIGrabDevice` の掴みは XInput2 の出来事を受ける。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Wants {
    Core(EventMask),
    Xi(XiMask),
}

impl Held {
    /// 掴みで受ける中核の出来事。XInput2 の掴みには無い。
    pub(super) const fn core(&self) -> Option<EventMask> {
        match self.wants {
            Wants::Core(events) => Some(events),
            Wants::Xi(_) => None,
        }
    }
}

/// 二つの装置の掴みと、それぞれを最後に掴んだ時刻。
#[derive(Debug, Default)]
pub(super) struct Grabs {
    pub(super) pointer: Option<Held>,
    pub(super) keyboard: Option<Held>,
    pointer_since: u32,
    keyboard_since: u32,
    passive: Vec<Passive>,
    /// 受け身の掴みで始まったキーボードの掴みを放す、キーの番号。
    pub(super) until_release: Option<u8>,
}

/// 掴みの要求の、二つの装置に共通の欄。
pub(super) struct Wanted {
    held: Held,
    time: u32,
}

impl Server {
    pub(super) fn grab_pointer(&mut self, client: Client, owner_events: u8, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let window = WindowId(fields.u32()?);
        let events = u32::from(fields.u16()?);
        let modes = [fields.u8()?, fields.u8()?];
        let confine = fields.u32()?;
        let cursor = fields.u32()?;
        let time = fields.u32()?;
        fields.done()?;
        if events & !POINTER_EVENTS.0 != 0 {
            return Err(Fail::Error(Code::Value, events));
        }
        if confine != 0 {
            self.window(WindowId(confine))?;
        }
        let events = EventMask(events);
        let wanted = self.wanted(Held { client, window, owner_events: owner_events == 1, wants: Wants::Core(events) }, owner_events, modes, time)?;
        if cursor != 0 && !self.resources.cursor(cursor) {
            return Err(Fail::Error(Code::Cursor, cursor));
        }
        // ポインタを閉じ込める掴み、止めて掴むこと、動きを間引く知らせと鍵盤の知らせは起こせない。
        if confine != 0 || modes != [1, 1] || events.intersects(mask::MOTION_HINT.or(mask::KEYMAP)) {
            return Err(Fail::Unsupported(Unsupported::Argument(26)));
        }
        let status = self.hold_pointer(&wanted);
        self.reply(client, status, |out| out);
        Ok(())
    }

    pub(super) fn grab_keyboard(&mut self, client: Client, owner_events: u8, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let window = WindowId(fields.u32()?);
        let time = fields.u32()?;
        let modes = [fields.u8()?, fields.u8()?];
        fields.skip(2)?;
        fields.done()?;
        let events = mask::KEY_PRESS.or(mask::KEY_RELEASE);
        let wanted = self.wanted(Held { client, window, owner_events: owner_events == 1, wants: Wants::Core(events) }, owner_events, modes, time)?;
        if modes != [1, 1] {
            return Err(Fail::Unsupported(Unsupported::Argument(31)));
        }
        let status = self.hold_keyboard(&wanted);
        self.reply(client, status, |out| out);
        Ok(())
    }

    /// `ChangeActivePointerGrab`。掴んでいる接続だけが、掴んだ時刻より後の時刻で、受ける出来事を替える。
    pub(super) fn change_active_pointer_grab(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let cursor = fields.u32()?;
        let time = fields.u32()?;
        let events = u32::from(fields.u16()?);
        fields.skip(2)?;
        fields.done()?;
        if events & !POINTER_EVENTS.0 != 0 {
            return Err(Fail::Error(Code::Value, events));
        }
        if cursor != 0 && !self.resources.cursor(cursor) {
            return Err(Fail::Error(Code::Cursor, cursor));
        }
        let time = if time == 0 { self.time } else { time };
        if later(time, self.time) || later(self.grabs.pointer_since, time) {
            return Ok(());
        }
        let events = EventMask(events);
        if events.intersects(mask::MOTION_HINT.or(mask::KEYMAP)) {
            return Err(Fail::Unsupported(Unsupported::Argument(30)));
        }
        if let Some(held) = self.grabs.pointer.as_mut()
            && held.client == client
            && held.core().is_some()
        {
            held.wants = Wants::Core(events);
        }
        Ok(())
    }

    /// 掴めるならポインタを掴み、掴みの答え (`GrabSuccess` など) を返す。
    pub(super) fn hold_pointer(&mut self, wanted: &Wanted) -> u8 {
        let status = self.status(self.grabs.pointer, wanted, self.grabs.pointer_since);
        if status == SUCCESS {
            let from = match self.grabs.pointer {
                Some(held) => held.window,
                None => self.pointer.within,
            };
            // 出入りは、前の掴みがあればその決まりで届く。
            self.cross(from, wanted.held.window, Crossing::grab(Mode::Grab, POINTER));
            self.grabs.pointer = Some(wanted.held);
            self.grabs.pointer_since = wanted.time;
        }
        status
    }

    /// 掴めるならキーボードを掴み、掴みの答えを返す。
    pub(super) fn hold_keyboard(&mut self, wanted: &Wanted) -> u8 {
        let status = self.status(self.grabs.keyboard, wanted, self.grabs.keyboard_since);
        if status == SUCCESS {
            let window = wanted.held.window;
            // 同じウィンドウの掴み直しは知らせない。
            if self.grabs.keyboard.is_none_or(|held| held.window != window) {
                let from = self.grabs.keyboard.map_or(self.focus.at, |held| Focus::Window(held.window));
                self.focus_change(from, Focus::Window(window), Mode::Grab);
            }
            self.grabs.keyboard = Some(wanted.held);
            self.grabs.keyboard_since = wanted.time;
        }
        status
    }

    /// 掴みの要求の欄を、Xorg の調べる順 (キーボードの止め方、ポインタの止め方、`owner_events`、ウィンドウ) に確かめる。
    /// 欄の止め方は、ポインタ、キーボードの順。
    pub(super) fn wanted(&self, held: Held, owner_events: u8, [pointer, keyboard]: [u8; 2], time: u32) -> Result<Wanted, Fail> {
        for value in [keyboard, pointer, owner_events] {
            if value > 1 {
                return Err(Fail::Error(Code::Value, value.into()));
            }
        }
        self.window(held.window)?;
        // 0 は CurrentTime。
        let time = if time == 0 { self.time } else { time };
        Ok(Wanted { held, time })
    }

    fn status(&self, held: Option<Held>, wanted: &Wanted, since: u32) -> u8 {
        // 他の接続の掴みと、種類 (中核と XInput2) の違う掴みは替えられない。
        let taken = |held: Held| held.client != wanted.held.client || held.core().is_some() != wanted.held.core().is_some();
        if held.is_some_and(taken) {
            ALREADY_GRABBED
        } else if !self.windows.viewable(wanted.held.window) {
            NOT_VIEWABLE
        } else if later(wanted.time, self.time) || later(since, wanted.time) {
            INVALID_TIME
        } else {
            SUCCESS
        }
    }

    /// `UngrabPointer` と `UngrabKeyboard` の時刻の欄が、掴みを放せる時刻か。
    fn releasing(&self, fields: &mut Fields<'_>, since: u32) -> Result<bool, Fail> {
        let time = fields.u32()?;
        fields.done()?;
        Ok(self.releasable(time, since))
    }

    /// `time` (0 は CurrentTime) が、`since` に掴んだ掴みを放せる時刻か。
    const fn releasable(&self, time: u32, since: u32) -> bool {
        let time = if time == 0 { self.time } else { time };
        !later(time, self.time) && !later(since, time)
    }

    /// `XIUngrabDevice`。掴んでいる接続の XInput2 の掴みだけを放す。
    pub(super) fn ungrab_xi(&mut self, client: Client, device: Device, time: u32) {
        let (held, since) = match device {
            Device::Pointer => (self.grabs.pointer, self.grabs.pointer_since),
            Device::Keyboard => (self.grabs.keyboard, self.grabs.keyboard_since),
        };
        if self.releasable(time, since) && held.is_some_and(|held| held.client == client && held.core().is_none()) {
            match device {
                Device::Pointer => self.release_pointer(),
                Device::Keyboard => self.release_keyboard(),
            }
        }
    }

    pub(super) fn ungrab_pointer(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        if self.releasing(fields, self.grabs.pointer_since)? && self.grabs.pointer.is_some_and(|held| held.client == client) {
            self.release_pointer();
        }
        Ok(())
    }

    pub(super) fn ungrab_keyboard(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        if self.releasing(fields, self.grabs.keyboard_since)? && self.grabs.keyboard.is_some_and(|held| held.client == client) {
            self.release_keyboard();
        }
        Ok(())
    }

    pub(super) fn release_pointer(&mut self) {
        if let Some(held) = self.grabs.pointer.take() {
            let within = self.pointer.within;
            self.cross(held.window, within, Crossing::grab(Mode::Ungrab, POINTER));
        }
    }

    pub(super) fn release_keyboard(&mut self) {
        self.grabs.until_release = None;
        if let Some(held) = self.grabs.keyboard.take() {
            let back = self.focus.at;
            self.focus_change(Focus::Window(held.window), back, Mode::Ungrab);
        }
    }

    /// 見えうるウィンドウでなくなった掴みを放す。
    pub(super) fn release_unviewable(&mut self) {
        if self.grabs.pointer.is_some_and(|held| !self.windows.viewable(held.window)) {
            self.release_pointer();
        }
        if self.grabs.keyboard.is_some_and(|held| !self.windows.viewable(held.window)) {
            self.release_keyboard();
        }
    }

    /// 閉じる接続の掴みを放す。
    pub(super) fn release_grabs(&mut self, client: Client) {
        self.drop_passive_of_client(client);
        if self.grabs.pointer.is_some_and(|held| held.client == client) {
            self.release_pointer();
        }
        if self.grabs.keyboard.is_some_and(|held| held.client == client) {
            self.release_keyboard();
        }
    }
}
