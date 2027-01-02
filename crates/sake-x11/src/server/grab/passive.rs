//! ボタンとキーの受け身の掴み (`GrabButton`・`GrabKey` と外す要求、`AllowEvents`)。重なりの調べ方と働き始める順は Xorg の
//! `dix/grabs.c` と `dix/events.c` に合わせる。

use super::Wants;
use self::pairs::Pairs;
use super::{Held, POINTER_EVENTS};
use crate::server::id::WindowId;
use crate::server::window::{EventMask, mask};
use crate::server::{Client, Code, Fail, Server, Unsupported};
use crate::wire::Fields;

pub(super) mod pairs;

/// 修飾キーを問わない。
const ANY_MODIFIER: u16 = 0x8000;
/// 一番小さいキーの番号。
const FIRST_KEY: u8 = 8;

/// 掴む装置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::server) enum Source {
    Button,
    Key,
}

impl Source {
    /// ボタンかキーの番号の欄が指す番号の範囲。0 はどれでも。
    fn details(self, detail: u8) -> Result<(u8, u8), Fail> {
        match (self, detail) {
            (Source::Button, 0) => Ok((1, u8::MAX)),
            (Source::Key, 0) => Ok((FIRST_KEY, u8::MAX)),
            (Source::Key, 1..FIRST_KEY) => Err(Fail::Error(Code::Value, u32::from(detail))),
            _ => Ok((detail, detail)),
        }
    }
}

/// 一つの受け身の掴み。
#[derive(Debug)]
pub(in crate::server) struct Passive {
    pub(in crate::server) source: Source,
    pub(in crate::server) held: Held,
    /// 掴む番号と修飾の状態の組。
    pairs: Pairs,
}

/// `AllowEvents`: 止めて掴むことが無いので、止まっている出来事は無い。値を確かめる。
pub(in crate::server) fn allow_events(mode: u8, fields: &mut Fields<'_>) -> Result<(), Fail> {
    fields.u32()?;
    fields.done()?;
    if mode > 7 { Err(Fail::Error(Code::Value, u32::from(mode))) } else { Ok(()) }
}

/// 修飾の欄が指す状態の範囲。
fn states(modifiers: u16) -> Result<(u8, u8), Fail> {
    if modifiers == ANY_MODIFIER {
        return Ok((0, u8::MAX));
    }
    u8::try_from(modifiers).map(|state| (state, state)).map_err(|_| Fail::Error(Code::Value, u32::from(modifiers)))
}

impl Server {
    /// 止めて掴むことはできない (能動の掴みと同じ)。
    fn asynchronous(pointer: u8, keyboard: u8, opcode: u8) -> Result<(), Fail> {
        for mode in [pointer, keyboard] {
            if mode > 1 {
                return Err(Fail::Error(Code::Value, u32::from(mode)));
            }
        }
        if [pointer, keyboard] == [1, 1] { Ok(()) } else { Err(Fail::Unsupported(Unsupported::Argument(opcode))) }
    }

    pub(in crate::server) fn grab_button(&mut self, client: Client, owner_events: u8, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let window = WindowId(fields.u32()?);
        let events = u32::from(fields.u16()?);
        let [pointer, keyboard] = fields.array()?;
        let confine = fields.u32()?;
        let cursor = fields.u32()?;
        let [button, _] = fields.array()?;
        let modifiers = fields.u16()?;
        fields.done()?;
        Server::asynchronous(pointer, keyboard, 28)?;
        let states = states(modifiers)?;
        if owner_events > 1 {
            return Err(Fail::Error(Code::Value, u32::from(owner_events)));
        }
        if events & !POINTER_EVENTS.0 != 0 {
            return Err(Fail::Error(Code::Value, events));
        }
        self.window(window)?;
        if confine != 0 {
            self.window(WindowId(confine))?;
        }
        if cursor != 0 && !self.resources.cursor(cursor) {
            return Err(Fail::Error(Code::Cursor, cursor));
        }
        let events = EventMask(events);
        // ポインタを閉じ込める掴みと、動きを間引く知らせと鍵盤の知らせは起こせない。
        if confine != 0 || events.intersects(mask::MOTION_HINT.or(mask::KEYMAP)) {
            return Err(Fail::Unsupported(Unsupported::Argument(28)));
        }
        let held = Held { client, window, owner_events: owner_events == 1, wants: Wants::Core(events) };
        self.add_passive(Passive { source: Source::Button, held, pairs: Pairs::product(Source::Button.details(button)?, states) })
    }

    pub(in crate::server) fn grab_key(&mut self, client: Client, owner_events: u8, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let window = WindowId(fields.u32()?);
        let modifiers = fields.u16()?;
        let [key, pointer, keyboard] = fields.array()?;
        fields.skip(3)?;
        fields.done()?;
        if owner_events > 1 {
            return Err(Fail::Error(Code::Value, u32::from(owner_events)));
        }
        Server::asynchronous(pointer, keyboard, 33)?;
        let details = Source::Key.details(key)?;
        let states = states(modifiers)?;
        self.window(window)?;
        let events = mask::KEY_PRESS.or(mask::KEY_RELEASE);
        let held = Held { client, window, owner_events: owner_events == 1, wants: Wants::Core(events) };
        self.add_passive(Passive { source: Source::Key, held, pairs: Pairs::product(details, states) })
    }

    /// 他の接続の掴みと重なれば `Access` の誤り。同じ組の掴みは置き換わり、新しいものから順に調べる。
    fn add_passive(&mut self, new: Passive) -> Result<(), Fail> {
        let same = |old: &Passive| old.source == new.source && old.held.window == new.held.window;
        if self.grabs.passive.iter().any(|old| same(old) && old.held.client != new.held.client && old.pairs.meets(&new.pairs)) {
            return Err(Fail::Error(Code::Access, 0));
        }
        self.grabs.passive.retain(|old| !(same(old) && old.pairs == new.pairs));
        self.grabs.passive.insert(0, new);
        Ok(())
    }

    /// `UngrabButton` と `UngrabKey`: 自分の掴みから、指す組を除く。
    pub(in crate::server) fn ungrab_passive(&mut self, client: Client, (source, detail): (Source, u8), fields: &mut Fields<'_>) -> Result<(), Fail> {
        let window = WindowId(fields.u32()?);
        let modifiers = fields.u16()?;
        fields.skip(2)?;
        fields.done()?;
        self.window(window)?;
        let removed = Pairs::product(source.details(detail)?, states(modifiers)?);
        for grab in &mut self.grabs.passive {
            if grab.source == source && grab.held.window == window && grab.held.client == client {
                grab.pairs.remove(&removed);
            }
        }
        self.grabs.passive.retain(|grab| !grab.pairs.is_empty());
        Ok(())
    }

    /// `path` (根から順) の上で、`detail` と `state` の組に合う最初の掴み。
    pub(in crate::server) fn passive(&self, source: Source, path: &[WindowId], (detail, state): (u8, u16)) -> Option<Held> {
        let [state, _] = state.to_le_bytes();
        path.iter().find_map(|&window| {
            let found = self.grabs.passive.iter().find(|grab| grab.source == source && grab.held.window == window && grab.pairs.holds(detail, state));
            found.map(|grab| grab.held).filter(|_| self.windows.viewable(window))
        })
    }

    /// 捨てたウィンドウの受け身の掴みを捨てる。
    pub(in crate::server) fn drop_passive_of_window(&mut self, window: WindowId) {
        self.grabs.passive.retain(|grab| grab.held.window != window);
    }

    /// 閉じる接続の受け身の掴みを捨てる。
    pub(in crate::server) fn drop_passive_of_client(&mut self, client: Client) {
        self.grabs.passive.retain(|grab| grab.held.client != client);
    }
}
