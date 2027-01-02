//! `NSNumber` の呼び出し。

use core::cmp::Ordering;

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::foundation::library::{Kind, Number};
use sake_mac_core::foundation::numeral::Numeral;
use sake_num::low_word;
use sake_process::input::Input;
use sake_x64::{Cpu, Reg};

use super::values::Held;
use super::{Messaging, unhandled};
use crate::calls::xmm;
use crate::calls::{Service, Stop};
use crate::end;

const fn argument() -> Stop {
    unhandled(end::Messaging::Argument)
}

const fn receiver() -> Stop {
    unhandled(end::Messaging::Receiver)
}

/// `at` の値。数でないものは `None`。
fn found(messaging: &Messaging, at: u64) -> Option<Numeral> {
    match messaging.values.held.get(&at) {
        Some(Held::Number(number)) => Some(*number),
        Some(Held::Array(_) | Held::Dictionary(_) | Held::Attributed { .. } | Held::Set(_)) | None => None,
    }
}

/// 引数のレジスタの値。
pub(super) fn made(cpu: &Cpu, kind: Kind) -> Result<Numeral, Stop> {
    let register = cpu.reg(Reg::Rdx);
    let float = || xmm::double(cpu, 0).map(f64::to_bits).ok_or_else(argument);
    Ok(match kind {
        // (`BOOL` は `signed char`)
        Kind::Bool => {
            let [byte, ..] = register.to_le_bytes();
            Numeral::Signed(i64::from(byte.cast_signed()))
        }
        Kind::Int => Numeral::Signed(i64::from(low_word(register).cast_signed())),
        Kind::UnsignedInt => Numeral::Signed(i64::from(low_word(register))),
        Kind::Integer | Kind::LongLong => Numeral::Signed(register.cast_signed()),
        Kind::UnsignedInteger | Kind::UnsignedLongLong => Numeral::Unsigned(register),
        Kind::Float => Numeral::Float(f32::from_bits(low_word(float()?))),
        Kind::Double => Numeral::Double(f64::from_bits(float()?)),
    })
}

/// `number` を `kind` で読んで、戻り値のレジスタに置く。
pub(super) fn read(cpu: &mut Cpu, number: Numeral, kind: Kind) -> Result<(), Stop> {
    let signed = number.signed().cast_unsigned();
    let integer = match kind {
        Kind::Bool => u64::from(number.truth()),
        Kind::Int | Kind::UnsignedInt => u64::from(low_word(signed)),
        Kind::Integer | Kind::LongLong => signed,
        Kind::UnsignedInteger | Kind::UnsignedLongLong => number.unsigned().ok_or_else(argument)?,
        Kind::Float => return xmm::set_double(cpu, u64::from(number.float().ok_or_else(argument)?.to_bits())).ok_or_else(argument),
        Kind::Double => return xmm::set_double(cpu, number.double().ok_or_else(argument)?.to_bits()).ok_or_else(argument),
    };
    cpu.set_reg(Reg::Rax, integer);
    Ok(())
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// `method` を行う。受け手は RDI、引数は RDX か XMM0。
    pub(super) fn number_call(&mut self, messaging: &mut Messaging, cpu: &mut Cpu, method: Number) -> Result<(), Stop> {
        let (this, first) = (cpu.reg(Reg::Rdi), cpu.reg(Reg::Rdx));
        let number = || found(messaging, this).ok_or_else(receiver);
        let answer = match method {
            Number::Make(kind) => {
                let value = made(cpu, kind)?;
                let at = self.autoreleased(messaging, this, &[])?;
                messaging.values.held.insert(at, Held::Number(value));
                at
            }
            Number::Read(kind) => return read(cpu, number()?, kind),
            // (数でないものとは等しくない)
            Number::IsEqual | Number::IsEqualToNumber => match (number()?, found(messaging, first)) {
                (this, Some(other)) => u64::from(this.order(other).ok_or_else(argument)?.is_eq()),
                (_, None) if method == Number::IsEqual => 0,
                (_, None) => return Err(argument()),
            },
            Number::Compare => {
                let other = found(messaging, first).ok_or_else(argument)?;
                match number()?.order(other).ok_or_else(argument)? {
                    Ordering::Less => u64::MAX,
                    Ordering::Equal => 0,
                    Ordering::Greater => 1,
                }
            }
            Number::Hash => number()?.hash_value().ok_or_else(argument)?,
            Number::StringValue => {
                let units = number()?.text().ok_or_else(argument)?.encode_utf16().collect();
                self.made(messaging, units)?
            }
        };
        cpu.set_reg(Reg::Rax, answer);
        Ok(())
    }
}
