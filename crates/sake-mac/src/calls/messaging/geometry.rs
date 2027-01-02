//! Foundation の矩形の関数の呼び出し。矩形はスタック、点と大きさは XMM のレジスタで渡る。計算は sake-mac-core の
//! `foundation::geometry`。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::appkit::screen::Frame;
use sake_mac_core::foundation::geometry::{self, Edge};
use sake_mac_core::foundation::library::Geometry;
use sake_process::input::Input;
use sake_x64::{Cpu, Reg};

use super::unhandled;
use crate::calls::{Service, Stop, xmm};
use crate::end;

const fn argument() -> Stop {
    unhandled(end::Messaging::Argument)
}

/// `at` 番からの二つの XMM レジスタの倍精度。
fn pair(cpu: &Cpu, at: usize) -> Result<[f64; 2], Stop> {
    let second = at.checked_add(1).ok_or_else(argument)?;
    Ok([xmm::double(cpu, at).ok_or_else(argument)?, xmm::double(cpu, second).ok_or_else(argument)?])
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// `function` を行う。
    pub(super) fn geometry_call(&mut self, cpu: &mut Cpu, function: Geometry) -> Result<(), Stop> {
        // (スタックの先頭は戻り先で、値で渡す矩形はその次から)
        let first = cpu.reg(Reg::Rsp).wrapping_add(8);
        let answer = match function {
            Geometry::EqualRects => u64::from(self.rect_at(first)? == self.rect_at(first.wrapping_add(32))?),
            Geometry::IntersectsRect => u64::from(geometry::intersects(self.rect_at(first)?, self.rect_at(first.wrapping_add(32))?)),
            Geometry::EqualSizes => u64::from(geometry::equal_sizes(pair(cpu, 0)?, pair(cpu, 2)?)),
            Geometry::PointInRect => u64::from(geometry::contains(self.rect_at(first)?, pair(cpu, 0)?)),
            Geometry::DivideRect => {
                let edge = Edge::from_value(cpu.reg(Reg::Rdx)).ok_or_else(argument)?;
                let amount = xmm::double(cpu, 0).ok_or_else(argument)?;
                let parts = geometry::divide(self.rect_at(first)?, amount, edge);
                for (part, into) in parts.into_iter().zip([cpu.reg(Reg::Rdi), cpu.reg(Reg::Rsi)]) {
                    self.give(into, &part.bytes())?;
                }
                0
            }
        };
        cpu.set_reg(Reg::Rax, answer);
        Ok(())
    }

    /// `at` の `NSRect`。
    fn rect_at(&mut self, at: u64) -> Result<Frame, Stop> {
        let mut words = [0.0; 4];
        let mut place = at;
        for word in &mut words {
            *word = f64::from_bits(self.pointer(place)?);
            place = place.wrapping_add(8);
        }
        let [x, y, width, height] = words;
        Ok(Frame { x, y, width, height })
    }
}
