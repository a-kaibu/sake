//! CoreFoundation の時間帯の名前の呼び出し。規則は `sake-mac-core` が持つ。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::stdio::Zone;
use sake_mac_core::zone::{self, Part};
use sake_process::input::Input;
use sake_x64::{Cpu, Reg};

use super::super::{Service, Stop};
use super::Done;
use crate::end::Case;

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    pub(super) fn time_zone(&mut self, cpu: &Cpu, call: Zone) -> Result<Done, Stop> {
        let (first, second) = (cpu.reg(Reg::Rdi), cpu.reg(Reg::Rsi));
        let value = match call {
            Zone::CopySystem => zone::ZONE,
            Zone::GetName if first == zone::ZONE => zone::STRING,
            Zone::GetLength if first == zone::STRING => sake_mem::guest::len64(zone::NAME.len()),
            // (UTF-8 の番地は持たない)
            Zone::GetCStringPointer if first == zone::STRING && sake_num::low_word(second) == zone::UTF8 => 0,
            Zone::GetBytes if first == zone::STRING => self.zone_bytes(cpu)?,
            Zone::Release if first == zone::ZONE => 0,
            Zone::GetName | Zone::GetLength | Zone::GetCStringPointer | Zone::GetBytes | Zone::Release => return Err(Stop::Unmeasured(Case::Command)),
        };
        Ok(Done::Value(value))
    }

    /// `CFStringGetBytes(string, range, encoding, lossByte, external, buffer, size, used)`。範囲は二つのレジスタ、
    /// 後の三つはスタックで渡る。
    fn zone_bytes(&mut self, cpu: &Cpu) -> Result<u64, Stop> {
        let part = Part { location: cpu.reg(Reg::Rsi), length: cpu.reg(Reg::Rdx) };
        // (四つめの引数は R10 に移って渡る)
        let [encoding, loss, external] = [Reg::R10, Reg::R8, Reg::R9].map(|reg| cpu.reg(reg));
        let stack = cpu.reg(Reg::Rsp).wrapping_add(8);
        let held = self.take(stack, 24)?;
        if held.len() < 24 {
            return Err(Stop::Unmeasured(Case::Address));
        }
        let [buffer, size, used] = [0, 8, 16].map(|at| u64::from_le_bytes(sake_num::field(&held, at)));
        if sake_num::low_word(encoding) != zone::UTF8 || loss.to_le_bytes()[0] != 0 || external.to_le_bytes()[0] != 0 {
            return Err(Stop::Unmeasured(Case::Flags));
        }
        let Some(bytes) = zone::copied(part, (buffer != 0).then_some(size)) else { return Err(Stop::Unmeasured(Case::Command)) };
        if buffer != 0 {
            self.store(buffer, bytes)?;
        }
        let count = sake_mem::guest::len64(bytes.len());
        if used != 0 {
            self.store(used, &count.to_le_bytes())?;
        }
        Ok(count)
    }
}
