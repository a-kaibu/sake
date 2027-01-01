//! `ptrace` の NT_PRFPREG (`struct user_fpsimd_state`) の読み書き。

use sake_arm64::fp::{Control, Status};
use sake_arm64::Vreg;
use sake_num::{Absent, OrAbsent as _};

use super::State;

/// `struct user_fpsimd_state` のバイト数。
pub(super) const SIMD_BYTES: usize = 528;

impl State {
    /// `struct user_fpsimd_state` の像。
    pub(super) fn simd(&self) -> Vec<u8> {
        // (FPSR と FPCR の書いて残るビットは、下の 32 ビットに収まる)
        let held = [self.cpu.status.register(), self.cpu.control.register()].map(sake_cpu::alu::low32);
        let words = self.trace.written.absent(Absent::Unset, held);
        let vectors = (0..32).flat_map(|number| self.cpu.vector(Vreg::new(number)).to_le_bytes());
        vectors.chain(words.into_iter().flat_map(u32::to_le_bytes)).chain(self.trace.reserved).collect()
    }

    pub(super) fn set_simd(&mut self, bytes: &[u8; SIMD_BYTES]) {
        let (vectors, rest) = bytes.split_at(512);
        for (number, sixteen) in (0..32).zip(vectors.as_chunks::<16>().0) {
            self.cpu.set_vector(Vreg::new(number), u128::from_le_bytes(*sixteen));
        }
        let (words, reserved) = rest.split_at(8);
        let mut written = [0; 2];
        for (slot, four) in written.iter_mut().zip(words.as_chunks::<4>().0) {
            *slot = u32::from_le_bytes(*four);
        }
        for (slot, byte) in self.trace.reserved.iter_mut().zip(reserved) {
            *slot = *byte;
        }
        let [status, control] = written;
        self.cpu.status = Status::from_register(status.into());
        self.cpu.control = Control::from_register(control.into());
        self.trace.written = Some(written);
    }
}
