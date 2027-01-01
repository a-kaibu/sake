//! `NSTextView` の呼び出し。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::appkit::library::TextMethod;
use sake_mac_core::appkit::views::Kind;
use sake_process::input::Input;
use sake_x64::{Cpu, Reg};

use super::{Messaging, receiver, yes};
use crate::calls::{Service, Stop};

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// `NSText` と `NSTextView` のメソッド。
    pub(super) fn text_view_call(&mut self, messaging: &mut Messaging, cpu: &Cpu, method: TextMethod) -> Result<u64, Stop> {
        let (this, value) = (cpu.reg(Reg::Rdi), cpu.reg(Reg::Rdx));
        // (入れる文字は、文字列か属性つきの文字列)
        let inserted = match method {
            TextMethod::Insert => Some(match Self::attributed(messaging, value) {
                Ok(units) => units.to_vec(),
                Err(_) => self.units(messaging, value)?,
            }),
            TextMethod::String | TextMethod::DrawsBackground | TextMethod::SetDrawsBackground | TextMethod::IsEditable | TextMethod::IsSelectable => None,
        };
        let Kind::Text { value: text, background } = Self::kind(messaging, this)? else { return Err(receiver()) };
        match method {
            TextMethod::String => {
                let units = text.clone();
                self.made(messaging, units)
            }
            TextMethod::DrawsBackground => Ok(u64::from(*background)),
            TextMethod::SetDrawsBackground => {
                *background = yes(value);
                Ok(0)
            }
            // (打てるかと選べるかを変えるメソッドは無い)
            TextMethod::IsEditable | TextMethod::IsSelectable => Ok(1),
            TextMethod::Insert => {
                // (選んでいる所を変えるメソッドは無いので、入れる所はいつも末尾)
                text.extend(inserted.into_iter().flatten());
                Ok(0)
            }
        }
    }
}
