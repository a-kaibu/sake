//! XInput2 の `FocusIn`・`FocusOut`。中核の知らせとは順と詳しさが違う (Xorg の `dix/enterleave.c` の
//! `DeviceFocusEvents`)。

use super::events::{FOCUS_IN, FOCUS_OUT, KEYBOARD, Notice};
use crate::server::crossing::Mode;
use crate::server::focus::Focus;
use crate::server::{ROOT, Server, WindowId};

/// 知らせの詳しさ (`NotifyAncestor` など) の番号。
const ANCESTOR: u8 = 0;
const VIRTUAL: u8 = 1;
const INFERIOR: u8 = 2;
const NONLINEAR: u8 = 3;
const NONLINEAR_VIRTUAL: u8 = 4;
const POINTER: u8 = 5;
const POINTER_ROOT: u8 = 6;
const NOTHING: u8 = 7;

impl Server {
    /// 焦点が `from` から `to` へ移ったことを知らせる。同じ所への移り (掴みの始めと終わり) は知らせない。
    pub(in crate::server) fn xi_focus_change(&mut self, from: Focus, to: Focus, mode: Mode) {
        if from == to {
            return;
        }
        let pointer = self.windows.at(self.pointer.at);
        match to {
            Focus::Nothing | Focus::PointerRoot => {
                self.xi_leave_focus(from, pointer, mode);
                let detail = if to == Focus::Nothing { NOTHING } else { POINTER_ROOT };
                self.focus_notice(ROOT, (FOCUS_IN, detail), mode);
                if to == Focus::PointerRoot {
                    self.focus_down(ROOT, pointer, POINTER, mode);
                    self.focus_notice(pointer, (FOCUS_IN, POINTER), mode);
                }
            }
            Focus::Window(to) => match from {
                Focus::Nothing | Focus::PointerRoot => {
                    self.xi_leave_focus(from, pointer, mode);
                    if to != ROOT {
                        self.focus_down(ROOT, to, NONLINEAR_VIRTUAL, mode);
                    }
                    self.focus_notice(to, (FOCUS_IN, NONLINEAR), mode);
                    if self.above(to, pointer) {
                        self.focus_down(to, pointer, POINTER, mode);
                    }
                }
                Focus::Window(from) => self.xi_between(from, to, pointer, mode),
            },
        }
    }

    /// `from` を離れる側の知らせ。
    fn xi_leave_focus(&mut self, from: Focus, pointer: WindowId, mode: Mode) {
        match from {
            Focus::Nothing | Focus::PointerRoot => {
                if from == Focus::PointerRoot {
                    self.focus_notice(pointer, (FOCUS_OUT, POINTER), mode);
                    self.focus_up(pointer, Some(ROOT), POINTER, mode);
                }
                let detail = if from == Focus::Nothing { NOTHING } else { POINTER_ROOT };
                self.focus_notice(ROOT, (FOCUS_OUT, detail), mode);
            }
            Focus::Window(from) => {
                if self.above(from, pointer) {
                    self.focus_notice(pointer, (FOCUS_OUT, POINTER), mode);
                    self.focus_up(pointer, Some(from), POINTER, mode);
                }
                self.focus_notice(from, (FOCUS_OUT, NONLINEAR), mode);
                self.focus_up(from, None, NONLINEAR_VIRTUAL, mode);
            }
        }
    }

    fn xi_between(&mut self, from: WindowId, to: WindowId, pointer: WindowId, mode: Mode) {
        let apart = |server: &Server, one: WindowId| server.above(one, pointer) && pointer != from && !server.above(from, pointer) && !server.above(pointer, from);
        if self.above(to, from) {
            self.focus_notice(from, (FOCUS_OUT, ANCESTOR), mode);
            self.focus_up(from, Some(to), VIRTUAL, mode);
            self.focus_notice(to, (FOCUS_IN, INFERIOR), mode);
            if apart(self, to) {
                self.focus_down(to, pointer, POINTER, mode);
            }
        } else if self.above(from, to) {
            if self.above(from, pointer) && pointer != from && !self.above(to, pointer) && !self.above(pointer, to) {
                self.focus_notice(pointer, (FOCUS_OUT, POINTER), mode);
                self.focus_up(pointer, Some(from), POINTER, mode);
            }
            self.focus_notice(from, (FOCUS_OUT, INFERIOR), mode);
            self.focus_down(from, to, VIRTUAL, mode);
            self.focus_notice(to, (FOCUS_IN, ANCESTOR), mode);
        } else {
            let line = self.windows.lineage(to);
            let common = self.windows.lineage(from).into_iter().find(|id| line.contains(id));
            if self.above(from, pointer) {
                self.focus_up(pointer, Some(from), POINTER, mode);
            }
            self.focus_notice(from, (FOCUS_OUT, NONLINEAR), mode);
            if from != ROOT {
                self.focus_up(from, common, NONLINEAR_VIRTUAL, mode);
            }
            if let Some(common) = common.filter(|_| to != ROOT) {
                self.focus_down(common, to, NONLINEAR_VIRTUAL, mode);
            }
            self.focus_notice(to, (FOCUS_IN, NONLINEAR), mode);
            if self.above(to, pointer) {
                self.focus_down(to, pointer, POINTER, mode);
            }
        }
    }

    /// `above` が `below` の先祖か (同じウィンドウは違う)。
    fn above(&self, above: WindowId, below: WindowId) -> bool {
        above != below && self.windows.lineage(below).contains(&above)
    }

    /// `child` の上の、`ancestor` より下 (無ければ根まで) の `FocusOut` を下から。
    fn focus_up(&mut self, child: WindowId, ancestor: Option<WindowId>, detail: u8, mode: Mode) {
        for id in self.windows.lineage(child).into_iter().skip(1).take_while(|id| Some(*id) != ancestor).collect::<Vec<_>>() {
            self.focus_notice(id, (FOCUS_OUT, detail), mode);
        }
    }

    /// `ancestor` より下の、`child` の上の `FocusIn` を上から。
    fn focus_down(&mut self, ancestor: WindowId, child: WindowId, detail: u8, mode: Mode) {
        let between: Vec<WindowId> = self.windows.lineage(child).into_iter().skip(1).take_while(|id| *id != ancestor).collect();
        for id in between.into_iter().rev() {
            self.focus_notice(id, (FOCUS_IN, detail), mode);
        }
    }

    fn focus_notice(&mut self, window: WindowId, (kind, detail): (u16, u8), mode: Mode) {
        let notice = Notice { kind, device: KEYBOARD, source: KEYBOARD, mode: mode.number(), detail, window, child: None };
        for client in self.xi_listeners(window, KEYBOARD, kind) {
            self.xi_notice(client, notice, 0);
        }
    }
}
