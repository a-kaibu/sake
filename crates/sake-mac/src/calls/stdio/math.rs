//! libm の関数の呼び出し。小数の引数は XMM、整数とポインタは RDI、`long double` はスタックに置かれる。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::math::{self, Answer, Call, Extended};
use sake_process::input::Input;
use sake_x64::{Cpu, Reg};

use super::{Done, Service, Stop};
use crate::calls::xmm;
use crate::end::Case;

/// ホストが呼ぶ libm の関数。
#[derive(Clone, Copy)]
pub(super) enum Libm {
    Fma,
    Fmod,
    Remainder,
    Frexp,
    Ldexp,
    Scalbln,
    Scalb,
    Modf,
    Nextafter,
    Nexttoward,
    Fdim,
    Logb,
    Floor,
    Trunc,
}

/// `at` 番目の小数の引数。
fn double(cpu: &Cpu, at: usize) -> Result<f64, Stop> {
    xmm::double(cpu, at).ok_or(Stop::Unmeasured(Case::Address))
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// libm の関数の引数を読んで答える。
    pub(super) fn math(&mut self, cpu: &Cpu, function: Libm) -> Result<Done, Stop> {
        let pointer = cpu.reg(Reg::Rdi);
        let call = match function {
            Libm::Fma => Call::Fma { x: double(cpu, 0)?, y: double(cpu, 1)?, z: double(cpu, 2)? },
            Libm::Fmod => Call::Fmod { x: double(cpu, 0)?, y: double(cpu, 1)? },
            Libm::Remainder => Call::Remainder { x: double(cpu, 0)?, y: double(cpu, 1)? },
            Libm::Frexp => Call::Frexp { x: double(cpu, 0)? },
            Libm::Ldexp => {
                let [a, b, c, d, ..] = pointer.to_le_bytes();
                Call::Ldexp { x: double(cpu, 0)?, n: i64::from(i32::from_le_bytes([a, b, c, d])) }
            }
            Libm::Scalbln => Call::Ldexp { x: double(cpu, 0)?, n: pointer.cast_signed() },
            Libm::Scalb => Call::Scalb { x: double(cpu, 0)?, n: double(cpu, 1)? },
            Libm::Modf => Call::Modf { x: double(cpu, 0)? },
            Libm::Nextafter => Call::Nextafter { x: double(cpu, 0)?, y: double(cpu, 1)? },
            Libm::Nexttoward => {
                // (戻り番地の上に 16 バイトで置かれる)
                let held = self.take(cpu.reg(Reg::Rsp).wrapping_add(8), 10)?;
                let &[a, b, c, d, e, f, g, h, low, high] = held.as_slice() else { return Err(Stop::Unmeasured(Case::Address)) };
                let toward = Extended { significand: u64::from_le_bytes([a, b, c, d, e, f, g, h]), top: u16::from_le_bytes([low, high]) };
                Call::Nexttoward { x: double(cpu, 0)?, toward }
            }
            Libm::Fdim => Call::Fdim { x: double(cpu, 0)?, y: double(cpu, 1)? },
            Libm::Logb => Call::Logb { x: double(cpu, 0)? },
            Libm::Floor => Call::Floor { x: double(cpu, 0)? },
            Libm::Trunc => Call::Trunc { x: double(cpu, 0)? },
        };
        let value = match math::evaluate(call) {
            Answer::Value(value) => value,
            Answer::Exponent { value, exponent } => {
                self.store(pointer, &exponent.to_le_bytes())?;
                value
            }
            Answer::Parts { fraction, whole } => {
                self.store(pointer, &whole.to_bits().to_le_bytes())?;
                fraction
            }
        };
        Ok(Done::Double(value.to_bits()))
    }
}
