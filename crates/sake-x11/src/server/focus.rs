//! 入力の焦点と、その移り変わりの `FocusIn`・`FocusOut` (Xorg の `dix/enterleave.c` の `CoreFocusEvents`。装置は一つ)。
//! キーボードの掴みの始めと終わりは、焦点は変えずに、掴んだウィンドウへ移って戻ったように知らせる。

use super::crossing::Mode;
use super::selection::later;
use super::id::WindowId;
use super::window::mask;
use super::{Client, Code, Fail, ROOT, Server};
use crate::wire::Fields;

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
    Nothing,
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
            Detail::Nothing => 7,
        }
    }
}

/// 焦点の在る所。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Focus {
    /// None。キーはどこにも届かない。
    Nothing,
    /// PointerRoot。ポインタのある所が焦点。
    #[default]
    PointerRoot,
    Window(WindowId),
}

impl Focus {
    /// 要求と返事の欄の値。
    pub(super) const fn number(self) -> u32 {
        match self {
            Focus::Nothing => 0,
            Focus::PointerRoot => 1,
            Focus::Window(window) => window.0,
        }
    }
}

/// 焦点のウィンドウが見えなくなったときの戻し先。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Revert {
    #[default]
    Nothing,
    PointerRoot,
    Parent,
}

impl Revert {
    const fn number(self) -> u8 {
        match self {
            Revert::Nothing => 0,
            Revert::PointerRoot => 1,
            Revert::Parent => 2,
        }
    }
}

/// 入力の焦点。
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct InputFocus {
    pub(super) at: Focus,
    revert: Revert,
    /// 焦点を移した時刻。
    since: u32,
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
    /// 焦点が `from` から `to` へ移ったことを知らせる。
    pub(super) fn focus_change(&mut self, from: Focus, to: Focus, mode: Mode) {
        if from == to {
            return;
        }
        match (from, to) {
            (Focus::Window(from), Focus::Window(to)) => self.between(from, to, mode),
            (Focus::Window(from), Focus::Nothing) => self.return_to_root(from, Detail::Nothing, mode),
            (Focus::Window(from), Focus::PointerRoot) => self.return_to_root(from, Detail::PointerRoot, mode),
            (Focus::Nothing, Focus::Window(to)) => self.leave_root(Detail::Nothing, to, mode),
            (Focus::PointerRoot, Focus::Window(to)) => self.leave_root(Detail::PointerRoot, to, mode),
            // None と PointerRoot の間は、根の窓だけが知る。
            (Focus::PointerRoot, Focus::Nothing) => {
                self.pointer_path(Turn::Out, mode);
                self.focus_event(ROOT, (Turn::Out, Detail::PointerRoot), mode);
                self.focus_event(ROOT, (Turn::In, Detail::Nothing), mode);
            }
            (Focus::Nothing, Focus::PointerRoot) => {
                self.focus_event(ROOT, (Turn::Out, Detail::Nothing), mode);
                self.focus_event(ROOT, (Turn::In, Detail::PointerRoot), mode);
                self.pointer_path(Turn::In, mode);
            }
            (Focus::Nothing, Focus::Nothing) | (Focus::PointerRoot, Focus::PointerRoot) => {}
        }
    }

    /// ポインタのあるウィンドウから根までに `NotifyPointer` を知らせる。出る知らせは下から、入る知らせは上から。
    fn pointer_path(&mut self, turn: Turn, mode: Mode) {
        let mut path = self.windows.lineage(self.pointer.within);
        if matches!(turn, Turn::In) {
            path.reverse();
        }
        for window in path {
            self.focus_event(window, (turn, Detail::Pointer), mode);
        }
    }

    fn leave_root(&mut self, root: Detail, to: WindowId, mode: Mode) {
        if matches!(root, Detail::PointerRoot) {
            self.pointer_path(Turn::Out, mode);
        }
        self.focus_event(ROOT, (Turn::Out, root), mode);
        if to != ROOT {
            self.focus_event(ROOT, (Turn::In, Detail::NonlinearVirtual), mode);
            self.focus_between(ROOT, to, (Turn::In, Detail::NonlinearVirtual), mode);
        }
        self.focus_event(to, (Turn::In, Detail::Nonlinear), mode);
        self.pointer_entered(to, None, mode);
    }

    fn return_to_root(&mut self, from: WindowId, root: Detail, mode: Mode) {
        self.pointer_left(from, None, mode);
        self.focus_event(from, (Turn::Out, Detail::Nonlinear), mode);
        let above: Vec<WindowId> = self.windows.lineage(from).into_iter().skip(1).collect();
        for window in above {
            self.focus_event(window, (Turn::Out, Detail::NonlinearVirtual), mode);
        }
        self.focus_event(ROOT, (Turn::In, root), mode);
        if matches!(root, Detail::PointerRoot) {
            self.pointer_path(Turn::In, mode);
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
    pub(super) fn inside(&self, window: WindowId, ancestor: WindowId) -> bool {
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

impl Server {
    pub(super) fn set_input_focus(&mut self, revert: u8, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let to = fields.u32()?;
        let time = fields.u32()?;
        fields.done()?;
        let revert = match revert {
            0 => Revert::Nothing,
            1 => Revert::PointerRoot,
            2 => Revert::Parent,
            _ => return Err(Fail::Error(Code::Value, u32::from(revert))),
        };
        let to = match to {
            0 => Focus::Nothing,
            1 => Focus::PointerRoot,
            number => {
                let window = WindowId(number);
                self.window(window)?;
                if !self.windows.viewable(window) {
                    return Err(Fail::Error(Code::Match, 0));
                }
                Focus::Window(window)
            }
        };
        // 0 は CurrentTime。今より後か、前に焦点を移した時より前の時刻の要求は、何もしない。
        let time = if time == 0 { self.time } else { time };
        if later(time, self.time) || later(self.focus.since, time) {
            return Ok(());
        }
        let from = self.focus.at;
        self.focus = InputFocus { at: to, revert, since: time };
        let mode = self.focus_mode();
        self.focus_change(from, to, mode);
        Ok(())
    }

    pub(super) fn get_input_focus(&mut self, client: Client, fields: &Fields<'_>) -> Result<(), Fail> {
        fields.done()?;
        let InputFocus { at, revert, .. } = self.focus;
        self.reply(client, revert.number(), |out| out.u32(at.number()));
        Ok(())
    }

    const fn focus_mode(&self) -> Mode {
        if self.grabs.keyboard.is_some() { Mode::WhileGrabbed } else { Mode::Normal }
    }

    /// 焦点のウィンドウが見えうるものでなくなったら、戻し先へ移す。
    pub(super) fn revert_focus(&mut self) {
        let Focus::Window(window) = self.focus.at else { return };
        if self.windows.viewable(window) {
            return;
        }
        let to = match self.focus.revert {
            Revert::Nothing => Focus::Nothing,
            Revert::PointerRoot => Focus::PointerRoot,
            Revert::Parent => {
                let above = self.windows.lineage(window).into_iter().find(|&above| self.windows.viewable(above));
                self.focus.revert = Revert::Nothing;
                above.map_or(Focus::Nothing, Focus::Window)
            }
        };
        let mode = self.focus_mode();
        self.focus.at = to;
        self.focus_change(Focus::Window(window), to, mode);
    }

    /// `window` が焦点の中 (焦点かその子孫) か。
    pub(super) fn focused(&self, window: WindowId) -> bool {
        match self.focus.at {
            Focus::Nothing => false,
            Focus::PointerRoot => true,
            Focus::Window(focus) => window == focus || self.inside(window, focus),
        }
    }
}
