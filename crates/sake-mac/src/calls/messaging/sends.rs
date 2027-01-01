//! `objc_msgSend` と `objc_msgSendSuper2` の、受け手へ送る呼び出し。構造体を返す形は受け手が一つ後ろのレジスタに来る。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::objc::library::Returns;
use sake_process::input::Input;
use sake_x64::{Cpu, Reg};

use super::{LONGEST, Messaging, unhandled};
use crate::calls::{Service, Stop};
use crate::end;

/// 送りの受け手とセレクタのレジスタ。
const fn message_registers(returns: Returns) -> (Reg, Reg) {
    match returns {
        Returns::Registers => (Reg::Rdi, Reg::Rsi),
        Returns::Memory => (Reg::Rsi, Reg::Rdx),
    }
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// 受け手へセレクタを送る: R11 に実装を置く。
    pub(super) fn send_message(&mut self, messaging: &Messaging, cpu: &mut Cpu, returns: Returns) -> Result<(), Stop> {
        let (to, name) = message_registers(returns);
        let receiver = cpu.reg(to);
        let isa = self.pointer(receiver)?;
        let selector = self.string(cpu.reg(name), LONGEST)?;
        let imp = self.found(messaging, messaging.runtime.lookup(isa, &selector), &self.sent(isa, receiver, &selector))?;
        cpu.set_reg(Reg::R11, imp);
        Ok(())
    }

    /// `objc_super` の受け手へ、そのクラスの上から送る: 受け手のレジスタを受け手にして、R11 に実装を置く。
    pub(super) fn send_super(&mut self, messaging: &Messaging, cpu: &mut Cpu, returns: Returns) -> Result<(), Stop> {
        let (to, name) = message_registers(returns);
        let sup = cpu.reg(to);
        let receiver = self.pointer(sup)?;
        let current = self.pointer(sup.wrapping_add(8))?;
        // (0 の受け手への `super` は、翻訳されたプログラムには現れない)
        if receiver == 0 {
            return Err(unhandled(end::Messaging::Receiver));
        }
        let selector = self.string(cpu.reg(name), LONGEST)?;
        let isa = self.pointer(receiver)?;
        let imp = self.found(messaging, messaging.runtime.lookup_super(current, &selector), &self.sent(isa, receiver, &selector))?;
        cpu.set_reg(to, receiver);
        cpu.set_reg(Reg::R11, imp);
        Ok(())
    }
}
