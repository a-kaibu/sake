//! `NSSet` の呼び出し。同じ物かを調べるのはゲストの機械語で、ここは中身を持つだけ。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::foundation::library::SetCall;
use sake_num::{Absent, OrAbsent as _, len64};
use sake_process::input::Input;
use sake_x64::{Cpu, Reg};
use std::collections::VecDeque;

use super::values::Held;
use super::{Messaging, unhandled};
use crate::calls::{Service, Stop};
use crate::end;

/// 集合の一つの物。`hash` は入れたときの `-hash`。
#[derive(Clone, Copy, Debug)]
pub(super) struct Member {
    pub(super) object: u64,
    pub(super) hash: u64,
}

const fn argument() -> Stop {
    unhandled(end::Messaging::Argument)
}

const fn receiver() -> Stop {
    unhandled(end::Messaging::Receiver)
}

/// `at` の集合の中身。
fn members(messaging: &mut Messaging, at: u64) -> Result<&mut Vec<Member>, Stop> {
    match messaging.values.held.get_mut(&at) {
        Some(Held::Set(members)) => Ok(members),
        Some(Held::Array(_) | Held::Dictionary(_) | Held::Attributed { .. } | Held::Number(_)) | None => Err(receiver()),
    }
}

/// `hash` の物のうち、`index` 番目。
fn same_hash(members: &[Member], hash: u64, mut index: usize) -> Option<u64> {
    for member in members {
        if member.hash == hash {
            let Some(left) = index.checked_sub(1) else { return Some(member.object) };
            index = left;
        }
    }
    None
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// `method` を行い、答えを RAX に置く。受け手は RDI、引数は RDX と R10。
    pub(super) fn set_call(&mut self, messaging: &mut Messaging, cpu: &mut Cpu, method: SetCall) -> Result<(), Stop> {
        let (this, first, second) = (cpu.reg(Reg::Rdi), cpu.reg(Reg::Rdx), cpu.reg(Reg::R10));
        let answer = match method {
            SetCall::New => self.new_set(messaging, this, Vec::new())?,
            SetCall::Init => {
                messaging.values.held.insert(this, Held::Set(Vec::new()));
                this
            }
            SetCall::WithObject => {
                // (nil は例外になる。扱わない)
                if first == 0 {
                    return Err(argument());
                }
                self.new_set(messaging, this, vec![first])?
            }
            SetCall::WithObjects => {
                let objects = self.listed_objects(cpu)?;
                self.new_set(messaging, this, objects)?
            }
            SetCall::WithArray => {
                let objects = messaging.values.array(first).ok_or_else(argument)?.to_vec();
                self.new_set(messaging, this, objects)?
            }
            SetCall::Pending => messaging.values.pending.get_mut(&this).and_then(VecDeque::pop_front).absent(Absent::Empty, 0),
            SetCall::Candidate => {
                let index = usize::try_from(second).map_err(|_| argument())?;
                same_hash(members(messaging, this)?, first, index).absent(Absent::PastEnd, 0)
            }
            SetCall::Add => {
                members(messaging, this)?.push(Member { object: first, hash: second });
                messaging.objects.retain(first);
                0
            }
            SetCall::Remove => {
                let held = members(messaging, this)?;
                if let Some(index) = held.iter().position(|member| member.object == first) {
                    let member = held.remove(index);
                    messaging.values.dropped.push_back(member.object);
                }
                0
            }
            SetCall::SameCount => {
                let other = members(messaging, first)?.len();
                u64::from(members(messaging, this)?.len() == other)
            }
            SetCall::At => {
                let index = usize::try_from(first).map_err(|_| argument())?;
                members(messaging, this)?.get(index).map(|member| member.object).absent(Absent::PastEnd, 0)
            }
            SetCall::Count => len64(members(messaging, this)?.len()),
            SetCall::Any => members(messaging, this)?.first().map(|member| member.object).absent(Absent::Empty, 0),
            SetCall::All => {
                let objects = members(messaging, this)?.iter().map(|member| member.object).collect();
                self.array(messaging, objects)?
            }
            SetCall::Unmeasured => return Err(argument()),
        };
        cpu.set_reg(Reg::Rax, answer);
        Ok(())
    }

    /// クラス `isa` の空の集合を作り、`objects` を入れる物として持つ。
    fn new_set(&mut self, messaging: &mut Messaging, isa: u64, objects: Vec<u64>) -> Result<u64, Stop> {
        let at = self.autoreleased(messaging, isa, &[])?;
        messaging.values.held.insert(at, Held::Set(Vec::new()));
        messaging.values.pending.insert(at, objects.into());
        Ok(at)
    }
}
