//! `NSComboBox` の呼び出し。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::appkit::library::ComboMethod;
use sake_mac_core::appkit::views::Offered;
use sake_num::{Absent, OrAbsent as _};
use sake_process::input::Input;
use sake_x64::{Cpu, Reg};

use super::{app, argument, receiver};
use crate::calls::{Messaging, Service, Stop};

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// `NSComboBox` のメソッド。
    pub(super) fn combo_call(&mut self, messaging: &mut Messaging, cpu: &mut Cpu, method: ComboMethod) -> Result<(), Stop> {
        let (this, value) = (cpu.reg(Reg::Rdi), cpu.reg(Reg::Rdx));
        let answer = match method {
            ComboMethod::Add => {
                let text = self.units(messaging, value)?;
                if !app(messaging)?.screen.add_item(this, Offered { object: value, text }) {
                    return Err(receiver());
                }
                // (欄は項目を持つ)
                messaging.objects.retain(value);
                0
            }
            ComboMethod::Count => sake_num::len64(app(messaging)?.screen.combo(this).ok_or_else(receiver)?.items.len()),
            // (無い番号を選ぶ形は測っていない)
            ComboMethod::Select => {
                let index = usize::try_from(value).map_err(|_| argument())?;
                if !app(messaging)?.screen.choose_item(this, index) {
                    return Err(argument());
                }
                0
            }
            // (選んでいないと -1)
            ComboMethod::Index => app(messaging)?.screen.combo(this).ok_or_else(receiver)?.selected.map(sake_num::len64).absent(Absent::NotFound, u64::MAX),
            // (選んでいないと nil)
            ComboMethod::Value => {
                let list = app(messaging)?.screen.combo(this).ok_or_else(receiver)?;
                list.selected.and_then(|index| list.items.get(index)).map(|item| item.object).absent(Absent::NotFound, 0)
            }
        };
        cpu.set_reg(Reg::Rax, answer);
        Ok(())
    }
}
