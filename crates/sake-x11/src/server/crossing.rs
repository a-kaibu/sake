//! ポインタの出入りの知らせ (`EnterNotify`・`LeaveNotify`)。

use super::grab::{Held, Wants};
use super::id::WindowId;
use super::window::{EventMask, mask};
use super::xinput::events::{self, Notice};
use super::{Client, ROOT, Server};

impl Server {
    /// ポインタのある一番深いウィンドウを調べ直し、変わっていれば出入りを知らせる。
    pub(super) fn retarget(&mut self, mode: Mode, source: u16) {
        let now = self.windows.at(self.pointer.at);
        let before = self.pointer.within;
        self.pointer.within = now;
        self.cross(before, now, Crossing { mode, state: 0, source, only: None });
    }

    /// ポインタが `from` から `to` へ移ったことの `LeaveNotify` と `EnterNotify` (X11 の Pointer Window Events) と、
    /// XInput2 の同じ出入り。中核の知らせを全て送ってから XInput2 を送る。
    pub(super) fn cross(&mut self, from: WindowId, to: WindowId, crossing: Crossing) {
        let edges = self.edges(from, to);
        for &(window, edge) in &edges {
            self.crossing(window, edge, crossing);
        }
        self.xi_crossings(&edges, Crossing { state: 0, ..crossing }, events::POINTER);
    }

    /// 装置の掴みの出入り (中核の知らせは無い)。
    pub(super) fn xi_cross(&mut self, from: WindowId, to: WindowId, crossing: Crossing) {
        let edges = self.edges(from, to);
        self.xi_crossings(&edges, crossing, crossing.source);
    }

    fn xi_crossings(&mut self, edges: &[(WindowId, Edge)], crossing: Crossing, device: u16) {
        for &(window, edge) in edges {
            if crossing.only.is_some_and(|only| only != window) {
                continue;
            }
            let kind = u16::from(edge.code);
            // 掴みの始めと終わりは、中核の装置では装置自身が出どころ。
            let source = if crossing.mode == Mode::Normal { crossing.source } else { device };
            let notice = Notice { kind, device, source, mode: crossing.mode.number(), detail: edge.detail, window, child: None };
            for client in self.xi_crossed(window, device, kind) {
                self.xi_notice(client, notice, crossing.state);
            }
        }
    }

    /// XInput2 の出入りを受ける接続。中核のポインタを XInput2 で掴んでいる間は、掴みで選んだ種類を掴んだ接続にだけ、
    /// どのウィンドウの出入りも知らせる (Xorg の `DeviceEnterLeaveEvent`)。
    fn xi_crossed(&self, window: WindowId, device: u16, kind: u16) -> Vec<Client> {
        match self.grabs.pointer {
            Some(Held { client, wants: Wants::Xi(chosen), .. }) if device == events::POINTER => {
                if chosen.has(kind) { vec![client] } else { Vec::new() }
            }
            _ => self.xi_listeners(window, device, kind),
        }
    }

    /// `from` から `to` への出入りを、知らせる順に並べる。
    fn edges(&self, from: WindowId, to: WindowId) -> Vec<(WindowId, Edge)> {
        let mut edges = Vec::new();
        if from == to {
            return edges;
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
            edges.push((from, Edge { code: 8, detail: 2, child: None }));
        }
        for (at, &id) in left.iter().enumerate() {
            edges.push((id, Edge::along(&left, at, linear, 8)));
        }
        for (at, &id) in entered.iter().enumerate().rev() {
            edges.push((id, Edge::along(&entered, at, linear, 7)));
        }
        if entered.is_empty() {
            edges.push((to, Edge { code: 7, detail: 2, child: None }));
        }
        edges
    }

    fn crossing(&mut self, window: WindowId, edge: Edge, crossing: Crossing) {
        let events = if edge.code == 7 { mask::ENTER } else { mask::LEAVE };
        let at = self.pointer.at;
        let origin = self.windows.origin(window);
        let time = self.time;
        // 1 は焦点の中、2 は同じ画面。
        let flags = if self.focused(window) { 3 } else { 2 };
        for client in self.crossed(window, events) {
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
                    .u8(crossing.mode.number())
                    .u8(flags)
            });
        }
    }

    /// `window` の出入りを受ける接続。ポインタを掴んでいる間は掴んだ接続だけで、掴んだウィンドウでは掴みの選びで、
    /// `owner_events` ならその接続の選びでも受ける (Xorg の `CoreEnterLeaveEvent`)。
    fn crossed(&self, window: WindowId, events: EventMask) -> Vec<Client> {
        let Some(grab) = self.grabs.pointer else { return self.listeners(window, events) };
        // XInput2 の掴みは中核の出来事を選んでいないので、`owner_events` の接続の選びだけが受ける。
        let chosen = window == grab.window && grab.core().is_some_and(|taken| taken.intersects(events));
        let own = grab.owner_events && self.listeners(window, events).contains(&grab.client);
        if chosen || own { vec![grab.client] } else { Vec::new() }
    }
}

/// 出入りの理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mode {
    Normal,
    Grab,
    Ungrab,
    /// 掴みの間に焦点を移した。
    WhileGrabbed,
}

impl Mode {
    /// 出来事の欄の番号。
    pub(super) const fn number(self) -> u8 {
        match self {
            Mode::Normal => 0,
            Mode::Grab => 1,
            Mode::Ungrab => 2,
            Mode::WhileGrabbed => 3,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Crossing {
    pub(super) mode: Mode,
    /// 中核の出来事の状態の旗。
    pub(super) state: u16,
    /// XInput2 の、出入りを起こした装置。
    pub(super) source: u16,
    /// XInput2 の掴みの出入りは、掴んだウィンドウでだけ知らせる。
    pub(super) only: Option<WindowId>,
}

impl Crossing {
    /// 装置 `source` の掴みの出入り。
    pub(super) const fn grab(mode: Mode, source: u16) -> Crossing {
        Crossing { mode, state: 0, source, only: None }
    }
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
