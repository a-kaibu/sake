//! メモリと、参照実行器から見た窓口。

use super::*;

/// 参照実行器から見たメモリ。
#[derive(Clone)]
pub(super) struct Model(pub(super) [Vec<u8>; MAPS.len()]);

impl Model {
    pub(super) fn fill(rng: &mut Rng, code: &[u8]) -> Model {
        let mut model = Model(MAPS.map(|map| (0..map.len).map(|_| rng.0.byte()).collect()));
        for (at, byte) in model.0[1].iter_mut().enumerate().take(DATA.len / 2) {
            *byte = PATTERN.to_le_bytes()[at % 8];
        }
        model.set_code(code);
        model
    }

    pub(super) fn set_code(&mut self, code: &[u8]) {
        self.0[0][..code.len()].copy_from_slice(code);
    }

    /// 一バイトの場所。`access` が許されなければ、CPU が報せる失敗。
    fn byte(&mut self, addr: u64, access: Access) -> Result<&mut u8, MemFault<Addr64>> {
        let fault = |cause| MemFault { addr: Addr64::new(addr), access, cause };
        for (map, page) in MAPS.iter().zip(&mut self.0) {
            if let Some(at) = map.offset(addr) {
                let allowed = match access {
                    Access::Read => true,
                    Access::Write => map.write,
                    Access::Execute => map.execute,
                };
                return if allowed { Ok(&mut page[at]) } else { Err(fault(Cause::Protection)) };
            }
        }
        Err(fault(Cause::NotPresent))
    }

    fn read(&mut self, addr: Addr64, out: &mut [u8], access: Access) -> Result<(), MemFault<Addr64>> {
        for (at, byte) in (0u64..).zip(out) {
            *byte = *self.byte(addr.wrapping_add(at).get(), access)?;
        }
        Ok(())
    }
}

impl Bus<Addr64> for Model {
    fn load(&mut self, addr: Addr64, out: &mut [u8]) -> Result<(), MemFault<Addr64>> {
        self.read(addr, out, Access::Read)
    }

    fn fetch(&mut self, addr: Addr64, out: &mut [u8]) -> Result<(), MemFault<Addr64>> {
        self.read(addr, out, Access::Execute)
    }

    fn store(&mut self, addr: Addr64, data: &[u8]) -> Result<(), MemFault<Addr64>> {
        for at in 0..data.len() as u64 {
            self.byte(addr.wrapping_add(at).get(), Access::Write)?;
        }
        for (at, byte) in (0u64..).zip(data) {
            *self.byte(addr.wrapping_add(at).get(), Access::Write)? = *byte;
        }
        Ok(())
    }
}

/// 参照実行器の止まった理由を、実 CPU の理由に直す。比べられない (OS か実行の統括が決める) ものは `None`。
pub(super) const fn stop(exit: Option<Exit>) -> Option<Stop> {
    Some(match exit {
        None => Stop::Done,
        Some(Exit::Fault(fault)) => Stop::Page(fault.addr.get()),
        Some(Exit::Trap(trap)) => match trap {
            Trap::Protection | Trap::Privileged | Trap::TooLong => Stop::Protection,
            Trap::Stack => Stop::Stack,
            Trap::DivideError(_) => Stop::Divide,
            Trap::SimdError(_) | Trap::FloatError(_) => Stop::Float,
            Trap::InvalidOpcode => Stop::Invalid,
            Trap::Breakpoint => Stop::Breakpoint,
            Trap::Interrupt(_) | Trap::SingleStep => return None,
            // INT1 の SIGTRAP は、一命令ごとのトラップと同じく、命令を終えた後に利用者の si_code で届く。
            Trap::Int1 => Stop::Done,
        },
        Some(Exit::Budget | Exit::Gate(_) | Exit::Syscall | Exit::Unsupported(_) | Exit::TimeStamp | Exit::LoadSegment(_) | Exit::System(_) | Exit::Far(_)) => return None,
    })
}
