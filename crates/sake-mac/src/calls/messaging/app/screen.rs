//! `NSScreen` のメソッド。画面は一つで、大きさは `sake_mac_core::appkit::screen` が持つ。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::appkit::library::{Class, ScreenMethod};
use sake_mac_core::appkit::screen::{FULL, SCALE, VISIBLE};
use sake_process::input::Input;
use sake_x64::{Cpu, Reg};

use super::{Messaging, app, argument, receiver};
use crate::calls::{Service, Stop, xmm};

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// `NSScreen` のメソッド。構造体を返すものは、RDI が返す場所で RSI が画面。
    pub(super) fn screen_call(&mut self, messaging: &mut Messaging, cpu: &mut Cpu, method: ScreenMethod) -> Result<(), Stop> {
        let this = cpu.reg(Reg::Rdi);
        let answer = match method {
            ScreenMethod::Screens => {
                let screen = self.main_screen(messaging)?;
                let array = self.instance(messaging, Class::Array)?;
                app(messaging)?.arrays.insert(array, vec![screen]);
                array
            }
            ScreenMethod::Main => self.main_screen(messaging)?,
            ScreenMethod::Frame | ScreenMethod::Visible => {
                Self::screen_at(messaging, cpu.reg(Reg::Rsi))?;
                let frame = if method == ScreenMethod::Frame { FULL } else { VISIBLE };
                self.give(this, &frame.bytes())?;
                this
            }
            ScreenMethod::Scale => {
                Self::screen_at(messaging, this)?;
                return xmm::set_double(cpu, SCALE.to_bits()).ok_or_else(argument);
            }
        };
        cpu.set_reg(Reg::Rax, answer);
        Ok(())
    }

    /// 一つだけの画面のオブジェクト。無ければ作り、手放さない。
    fn main_screen(&mut self, messaging: &mut Messaging) -> Result<u64, Stop> {
        if let Some(at) = app(messaging)?.main_screen {
            return Ok(at);
        }
        let at = self.instance(messaging, Class::Screen)?;
        messaging.objects.retain(at);
        app(messaging)?.main_screen = Some(at);
        Ok(at)
    }

    /// `at` が画面でなければ断る。
    fn screen_at(messaging: &mut Messaging, at: u64) -> Result<(), Stop> {
        if app(messaging)?.main_screen == Some(at) { Ok(()) } else { Err(receiver()) }
    }
}
