//! スタックの積み下ろしの命令の実行。

use crate::exec::{Bus, Ctx, Done, Exit, Store, address_of};
use crate::inst::{Place, StackOp};
use crate::state::Width;

impl<B: Bus> Ctx<'_, B> {
    pub(super) fn stack(&mut self, op: StackOp) -> Result<Done, Exit> {
        Ok(match op {
            StackOp::Push { src } => {
                let value = self.value(Width::W32, src)?;
                Done::store(Some(self.push(value)))
            }
            StackOp::Pop { dst } => {
                let value = self.pop()?;
                match dst {
                    Place::Reg(reg) => {
                        self.next.set_part(reg, value);
                        Done::NOTHING
                    }
                    // メモリの宛先のアドレスは、ESP を進めた後の値で計算する。
                    Place::Mem(mem) => {
                        Done::store(Some(Store::value(address_of(&self.next, mem), Width::W32, value)))
                    }
                }
            }
            StackOp::Pushad { narrow } => Done::store(Some(self.push_all(narrow))),
            StackOp::Popad { narrow } => {
                self.pop_all(narrow)?;
                Done::NOTHING
            }
            StackOp::Pushf { narrow: false } => Done::store(Some(self.push(self.old.flags.pushed()))),
            StackOp::Pushf { narrow: true } => Done::store(Some(self.push_word(self.old.flags.pushed()))),
            StackOp::Popf { narrow } => {
                let value = if narrow { self.old.flags.word_popped(self.pop_word()?) } else { self.pop()? };
                self.next.flags = self.old.flags.popped(value);
                Done::NOTHING
            }
        })
    }
}
