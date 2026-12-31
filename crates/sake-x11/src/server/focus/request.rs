//! 焦点を移す要求と聞く要求、見えなくなった焦点の戻し。

use super::{Focus, InputFocus, Revert};
use crate::server::crossing::Mode;
use crate::server::id::WindowId;
use crate::server::selection::later;
use crate::server::{Client, Code, Fail, Server};
use crate::wire::Fields;

impl Server {
    pub(in crate::server) fn set_input_focus(&mut self, revert: u8, fields: &mut Fields<'_>) -> Result<(), Fail> {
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

    pub(in crate::server) fn get_input_focus(&mut self, client: Client, fields: &Fields<'_>) -> Result<(), Fail> {
        fields.done()?;
        let InputFocus { at, revert, .. } = self.focus;
        self.reply(client, revert.number(), |out| out.u32(at.number()));
        Ok(())
    }

    const fn focus_mode(&self) -> Mode {
        if self.grabs.keyboard.is_some() { Mode::WhileGrabbed } else { Mode::Normal }
    }

    /// 焦点のウィンドウが見えうるものでなくなったら、戻し先へ移す。
    pub(in crate::server) fn revert_focus(&mut self) {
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
    pub(in crate::server) fn focused(&self, window: WindowId) -> bool {
        match self.focus.at {
            Focus::Nothing => false,
            Focus::PointerRoot => true,
            Focus::Window(focus) => window == focus || self.inside(window, focus),
        }
    }
}
