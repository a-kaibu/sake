//! CoreFoundation の時計と辞書の関数と、ゾーンの関数の呼び出し。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::foundation::library::{Collection, System};
use sake_mac_core::foundation::time::absolute_time;
use sake_process::input::Input;
use sake_x64::{Cpu, Reg};

use super::{Messaging, unhandled};
use crate::calls::{Service, Stop, xmm};
use crate::end;

/// ゾーンの塊の大きさ。中身は使わず、番地だけがゾーンを名指す。
const ZONE: u64 = 16;

const fn argument() -> Stop {
    unhandled(end::Messaging::Argument)
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// `function` を行う。
    ///
    /// # 契約
    /// - 拒む: 作っていないゾーンを返すのは `Unsupported` @test(sake-mac::messaging recycling_an_unmade_zone_stops)
    /// - 後: macOS と同じ答え @test(sake-mac::messaging core_foundation_functions_answer_as_recorded)
    pub(super) fn system_call(&mut self, messaging: &mut Messaging, cpu: &mut Cpu, function: System) -> Result<(), Stop> {
        match function {
            System::AbsoluteTime => {
                let seconds = absolute_time(self.host.wall().since_unix_epoch());
                xmm::set_double(cpu, seconds.to_bits()).ok_or_else(argument)?;
            }
            System::DictionaryValue => {
                // (鍵は第 2 引数。`objectForKey:` と同じ引数の位置に置き直して調べる)
                let key = cpu.reg(Reg::Rsi);
                cpu.set_reg(Reg::Rdx, key);
                self.collection_call(messaging, cpu, Collection::Lookup)?;
            }
            System::DefaultZone => {
                let zone = self.default_zone(messaging)?;
                cpu.set_reg(Reg::Rax, zone);
            }
            System::CreateZone => {
                let zone = self.allocate(ZONE)?;
                messaging.held.zones.insert(zone);
                cpu.set_reg(Reg::Rax, zone);
            }
            System::RecycleZone => {
                let zone = cpu.reg(Reg::Rdi);
                if !messaging.held.zones.remove(&zone) {
                    return Err(argument());
                }
                if !self.libc.heap.release(zone) {
                    return Err(Stop::End(end::state("ゾーンのメモリが確保の帳簿に無い")));
                }
            }
        }
        Ok(())
    }

    /// 始めの呼び出しで作る、いつも同じゾーン。
    fn default_zone(&mut self, messaging: &mut Messaging) -> Result<u64, Stop> {
        if let Some(zone) = messaging.held.default_zone {
            return Ok(zone);
        }
        let zone = self.allocate(ZONE)?;
        messaging.held.default_zone = Some(zone);
        Ok(zone)
    }
}
