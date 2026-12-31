//! キーボードの掴みの始めと終わりの `FocusIn`・`FocusOut`。入力の焦点は PointerRoot のままで、掴みの間だけ掴んだウィンドウに
//! 移ったように知らせる (Xorg の `dix/enterleave.c` の `CoreFocusEvents`。装置は一つ)。

use super::crossing::Mode;
use super::id::WindowId;
use super::window::mask;
use super::{ROOT, Server};

/// 知らせの詳しさ (`NotifyAncestor` など)。
#[derive(Clone, Copy)]
enum Detail {
    Ancestor,
    Virtual,
    Inferior,
    Nonlinear,
    NonlinearVirtual,
    Pointer,
    PointerRoot,
}

impl Detail {
    /// 出来事の欄の番号。
    const fn number(self) -> u8 {
        match self {
            Detail::Ancestor => 0,
            Detail::Virtual => 1,
            Detail::Inferior => 2,
            Detail::Nonlinear => 3,
            Detail::NonlinearVirtual => 4,
            Detail::Pointer => 5,
            Detail::PointerRoot => 6,
        }
    }
}

#[derive(Clone, Copy)]
enum Turn {
    In,
    Out,
}

impl Turn {
    /// 出来事の番号 (`FocusIn` は 9、`FocusOut` は 10)。
    const fn code(self) -> u8 {
        match self {
            Turn::In => 9,
            Turn::Out => 10,
        }
    }
}

impl Server {
    /// 焦点が `from` から `to` へ移ったことを知らせる。`None` は PointerRoot。
    pub(super) fn focus_change(&mut self, from: Option<WindowId>, to: Option<WindowId>, mode: Mode) {
        match (from, to) {
            (None, None) => {}
            (None, Some(to)) => self.leave_root(to, mode),
            (Some(from), None) => self.return_to_root(from, mode),
            (Some(from), Some(to)) => self.between(from, to, mode),
        }
    }

    fn leave_root(&mut self, to: WindowId, mode: Mode) {
        for window in self.windows.lineage(self.pointer.within) {
            self.focus_event(window, (Turn::Out, Detail::Pointer), mode);
        }
        self.focus_event(ROOT, (Turn::Out, Detail::PointerRoot), mode);
        if to != ROOT {
            self.focus_event(ROOT, (Turn::In, Detail::NonlinearVirtual), mode);
            self.focus_between(ROOT, to, (Turn::In, Detail::NonlinearVirtual), mode);
        }
        self.focus_event(to, (Turn::In, Detail::Nonlinear), mode);
        self.pointer_entered(to, None, mode);
    }

    fn return_to_root(&mut self, from: WindowId, mode: Mode) {
        self.pointer_left(from, None, mode);
        self.focus_event(from, (Turn::Out, Detail::Nonlinear), mode);
        let above: Vec<WindowId> = self.windows.lineage(from).into_iter().skip(1).collect();
        for window in above {
            self.focus_event(window, (Turn::Out, Detail::NonlinearVirtual), mode);
        }
        self.focus_event(ROOT, (Turn::In, Detail::PointerRoot), mode);
        let mut path = self.windows.lineage(self.pointer.within);
        path.reverse();
        for window in path {
            self.focus_event(window, (Turn::In, Detail::Pointer), mode);
        }
    }

    fn between(&mut self, from: WindowId, to: WindowId, mode: Mode) {
        if self.inside(to, from) {
            self.pointer_left(from, Some(to), mode);
            self.focus_event(from, (Turn::Out, Detail::Inferior), mode);
            self.focus_between(from, to, (Turn::In, Detail::Virtual), mode);
            self.focus_event(to, (Turn::In, Detail::Ancestor), mode);
        } else if self.inside(from, to) {
            self.focus_event(from, (Turn::Out, Detail::Ancestor), mode);
            self.focus_between(to, from, (Turn::Out, Detail::Virtual), mode);
            self.focus_event(to, (Turn::In, Detail::Inferior), mode);
            self.pointer_entered(to, Some(from), mode);
        } else {
            let up = self.windows.lineage(to);
            let common = self.windows.lineage(from).into_iter().find(|window| up.contains(window)).unwrap_or(ROOT);
            self.pointer_left(from, None, mode);
            self.focus_event(from, (Turn::Out, Detail::Nonlinear), mode);
            self.focus_between(common, from, (Turn::Out, Detail::NonlinearVirtual), mode);
            self.focus_between(common, to, (Turn::In, Detail::NonlinearVirtual), mode);
            self.focus_event(to, (Turn::In, Detail::Nonlinear), mode);
            self.pointer_entered(to, None, mode);
        }
    }

    /// `window` が `ancestor` の子孫か。
    fn inside(&self, window: WindowId, ancestor: WindowId) -> bool {
        window != ancestor && self.windows.lineage(window).contains(&ancestor)
    }

    /// `above` と `below` の間 (両端は含まない) の窓に知らせる。出る知らせは下から、入る知らせは上から。
    fn focus_between(&mut self, above: WindowId, below: WindowId, told: (Turn, Detail), mode: Mode) {
        let mut path = Vec::new();
        for window in self.windows.lineage(below).into_iter().skip(1) {
            if window == above {
                break;
            }
            path.push(window);
        }
        if matches!(told.0, Turn::In) {
            path.reverse();
        }
        for window in path {
            self.focus_event(window, told, mode);
        }
    }

    /// ポインタのあるウィンドウが `parent` の子孫なら、そこから `parent` の下まで `NotifyPointer` で出る。`except` の先祖か
    /// 子孫にポインタがあれば、知らせない。
    fn pointer_left(&mut self, parent: WindowId, except: Option<WindowId>, mode: Mode) {
        let at = self.pointer.within;
        if !self.inside(at, parent) || except.is_some_and(|except| self.inside(at, except) || self.inside(except, at)) {
            return;
        }
        for window in self.windows.lineage(at) {
            if window == parent {
                break;
            }
            self.focus_event(window, (Turn::Out, Detail::Pointer), mode);
        }
    }

    /// ポインタのあるウィンドウが `parent` の子孫なら、`parent` の下からそこまで `NotifyPointer` で入る。`except` か、その
    /// 先祖か子孫にポインタがあれば、知らせない。
    fn pointer_entered(&mut self, parent: WindowId, except: Option<WindowId>, mode: Mode) {
        let at = self.pointer.within;
        if !self.inside(at, parent) || except.is_some_and(|except| at == except || self.inside(at, except) || self.inside(except, at)) {
            return;
        }
        self.focus_between(parent, at, (Turn::In, Detail::Pointer), mode);
        self.focus_event(at, (Turn::In, Detail::Pointer), mode);
    }

    fn focus_event(&mut self, window: WindowId, (turn, detail): (Turn, Detail), mode: Mode) {
        for client in self.listeners(window, mask::FOCUS) {
            self.event(client, turn.code(), detail.number(), |out| out.u32(window.0).u8(mode.number()));
        }
    }
}
