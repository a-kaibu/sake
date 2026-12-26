//! ポインタとボタンとキー。

use sake_geom::Point;
use sake_geom::Size;

use super::id::WindowId;
use super::window::{EventMask, mask};
use crate::keyboard::{SHIFT, Stroke};
use super::{Client, ROOT, Server, Unsupported};

/// Shift を押している状態の旗。
const SHIFTED: u16 = 1;
/// 押している最初のボタン (左) の状態の旗。
const BUTTON1: u16 = 0x100;

#[derive(Clone, Copy, Debug)]
pub(super) struct Pointer {
    pub(super) at: Point<i32>,
    /// 画面に送った最後の時刻からの、接続の中の位置。
    pub(super) within: WindowId,
}

impl Pointer {
    /// Xorg は画面の中央から始める。
    pub(super) fn centre(screen: Size<u16>) -> Pointer {
        Pointer { at: Point { x: i32::from(screen.width / 2), y: i32::from(screen.height / 2) }, within: ROOT }
    }
}

impl Server {
    /// ポインタを `at` に動かして、左のボタンを押して離す。`time` は出来事の時刻 (ミリ秒)。
    ///
    /// 動きの知らせを間引くと選んだウィンドウ (PointerMotionHint) があれば、出来事を起こせないので [`Unsupported`] で止め、
    /// 何も送らない。
    pub fn click(&mut self, at: Point<i32>, time: u32) -> Result<(), Unsupported> {
        let target = self.windows.at(at);
        for id in self.windows.lineage(target) {
            if self.windows.get(id).is_some_and(|window| window.selects(mask::MOTION_HINT)) {
                return Err(Unsupported::Event(6));
            }
        }
        self.time = time;
        if at != self.pointer.at {
            self.pointer.at = at;
            self.retarget(Mode::Normal);
            if let Some((event, child)) = self.receiver(target, mask::MOTION) {
                for client in self.listeners(event, mask::MOTION) {
                    self.pointer_event(client, (6, 0), Delivery { event, child, state: 0 });
                }
            }
        }
        let Some((event, child)) = self.receiver(target, mask::BUTTON_PRESS) else { return Ok(()) };
        // 押している間は、押した接続が押したウィンドウを掴む。離したことは、その接続が選んでいれば送る。
        for client in self.listeners(event, mask::BUTTON_PRESS) {
            self.pointer_event(client, (4, 1), Delivery { event, child, state: 0 });
            // 掴みの始めと終わりには、ポインタが掴んだウィンドウへ移って戻ったのと同じ出入りを知らせる。
            self.cross(target, event, Crossing { mode: Mode::Grab, state: BUTTON1 });
            if self.listeners(event, mask::BUTTON_RELEASE).contains(&client) {
                self.pointer_event(client, (5, 1), Delivery { event, child, state: BUTTON1 });
            }
            self.cross(event, target, Crossing { mode: Mode::Ungrab, state: 0 });
        }
        Ok(())
    }

    /// `stroke` のキーを打つ。入力の焦点は PointerRoot なので、ポインタのある所のウィンドウが受ける。`time` は出来事の時刻
    /// (ミリ秒)。
    pub fn type_stroke(&mut self, stroke: Stroke, time: u32) {
        self.time = time;
        if stroke.shifted() {
            self.key(Key::Down, SHIFT, 0);
        }
        let state = if stroke.shifted() { SHIFTED } else { 0 };
        self.key(Key::Down, stroke.code(), state);
        self.key(Key::Up, stroke.code(), state);
        if stroke.shifted() {
            self.key(Key::Up, SHIFT, SHIFTED);
        }
    }

    fn key(&mut self, key: Key, code: u8, state: u16) {
        let (number, events) = match key {
            Key::Down => (2, mask::KEY_PRESS),
            Key::Up => (3, mask::KEY_RELEASE),
        };
        let Some((event, child)) = self.receiver(self.windows.at(self.pointer.at), events) else { return };
        for client in self.listeners(event, events) {
            self.pointer_event(client, (number, code), Delivery { event, child, state });
        }
    }

    /// ポインタのある一番深いウィンドウを調べ直し、変わっていれば出入りを知らせる。
    pub(super) fn retarget(&mut self, mode: Mode) {
        let now = self.windows.at(self.pointer.at);
        let before = self.pointer.within;
        self.pointer.within = now;
        self.cross(before, now, Crossing { mode, state: 0 });
    }

    /// ポインタが `from` から `to` へ移ったことの `LeaveNotify` と `EnterNotify` (X11 の Pointer Window Events)。
    fn cross(&mut self, from: WindowId, to: WindowId, crossing: Crossing) {
        if from == to {
            return;
        }
        let up = self.windows.lineage(from);
        let down = self.windows.lineage(to);
        // 共通の先祖より下の、`from` の側 (下から) と `to` の側 (下から)。
        let mut left = Vec::new();
        for &id in &up {
            if down.contains(&id) {
                break;
            }
            left.push(id);
        }
        let mut entered = Vec::new();
        for &id in &down {
            if up.contains(&id) {
                break;
            }
            entered.push(id);
        }
        // detail: Ancestor 0、Virtual 1、Inferior 2、Nonlinear 3、NonlinearVirtual 4。
        let linear = left.is_empty() || entered.is_empty();
        if left.is_empty() {
            self.crossing(from, Edge { code: 8, detail: 2, child: None }, crossing);
        }
        for (at, &id) in left.iter().enumerate() {
            self.crossing(id, Edge::along(&left, at, linear, 8), crossing);
        }
        for (at, &id) in entered.iter().enumerate().rev() {
            self.crossing(id, Edge::along(&entered, at, linear, 7), crossing);
        }
        if entered.is_empty() {
            self.crossing(to, Edge { code: 7, detail: 2, child: None }, crossing);
        }
    }

    fn crossing(&mut self, window: WindowId, edge: Edge, crossing: Crossing) {
        let events = if edge.code == 7 { mask::ENTER } else { mask::LEAVE };
        let at = self.pointer.at;
        let origin = self.windows.origin(window);
        let time = self.time;
        for client in self.listeners(window, events) {
            self.event(client, edge.code, edge.detail, |out| {
                out.u32(time)
                    .u32(ROOT.0)
                    .u32(window.0)
                    .u32(WindowId::or_none(edge.child))
                    .i16(at.x)
                    .i16(at.y)
                    .i16(at.x.saturating_sub(origin.x))
                    .i16(at.y.saturating_sub(origin.y))
                    .u16(crossing.state)
                    .u8(match crossing.mode {
                        Mode::Normal => 0,
                        Mode::Grab => 1,
                        Mode::Ungrab => 2,
                    })
                    // 入力の焦点は PointerRoot なので、どのウィンドウも焦点の中。同じ画面の旗と合わせて 3。
                    .u8(3)
            });
        }
    }

    /// `source` から上へ、`events` を選んだ最初のウィンドウと、そこから `source` への道の子。
    fn receiver(&self, source: WindowId, events: EventMask) -> Option<(WindowId, Option<WindowId>)> {
        let mut child = None;
        for id in self.windows.lineage(source) {
            let window = self.windows.get(id)?;
            if window.selects(events) {
                return Some((id, child));
            }
            if window.do_not_propagate.intersects(events) {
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

/// キーの上げ下げ。
#[derive(Clone, Copy)]
enum Key {
    Down,
    Up,
}

/// 出入りの理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mode {
    Normal,
    Grab,
    Ungrab,
}

#[derive(Clone, Copy)]
struct Crossing {
    mode: Mode,
    state: u16,
}

/// 出入りの出来事の、ウィンドウごとに違う欄。
#[derive(Clone, Copy)]
struct Edge {
    code: u8,
    detail: u8,
    child: Option<WindowId>,
}

impl Edge {
    /// ポインタの側から数えて `at` 番目のウィンドウの出入り。`path` は共通の先祖より下の道で、下から。`linear` は片方が他方の
    /// 子孫であること。
    fn along(path: &[WindowId], at: usize, linear: bool, code: u8) -> Edge {
        let detail = match (at, linear) {
            (0, true) => 0,
            (_, true) => 1,
            (0, false) => 3,
            (_, false) => 4,
        };
        Edge { code, detail, child: at.checked_sub(1).and_then(|below| path.get(below)).copied() }
    }
}

/// ボタンとキーの出来事の届け先。
#[derive(Clone, Copy)]
struct Delivery {
    event: WindowId,
    child: Option<WindowId>,
    state: u16,
}
