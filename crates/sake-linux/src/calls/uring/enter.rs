//! io_uring_enter(2)。

use sake_core::host::{Clock, Console, Control};
use sake_cpu::alu::low32;
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_linux_core::uring::{Completion, Taken, Verdict, flags, judge};

use super::perform::Performed;
use super::state::Window;
use crate::calls::{Failure, Service};
use crate::end::{Case, state};
use crate::errno::Errno;
use crate::input::Input;

/// `IORING_ENTER_GETEVENTS`。
const GET_EVENTS: u32 = 1;
/// `IORING_ENTER_EXT_ARG`。
const EXTENDED: u32 = 1 << 3;
/// `IORING_ENTER_REGISTERED_RING`。
const REGISTERED: u32 = 1 << 4;
/// 6.8 の知る `IORING_ENTER_*`。
const KNOWN: u32 = 0x1F;
/// 登録できる輪の記述子の数 (`IO_RINGFD_REG_MAX`)。
const REGISTRY: u32 = 16;
/// `struct io_uring_getevents_arg` のバイト数。
const EXTENDED_ARGUMENT: usize = 24;

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// io_uring_enter(2)。要求を受け付けて行い、`GETEVENTS` なら溢れた答えを出し直して、答えの数を確かめる。
    ///
    /// # 契約
    /// - 拒む: Linux の順に、EINVAL・EBADF・EOPNOTSUPP・EEXIST・EFAULT。持たない操作と、答えの足りない待ちは扱わない使い方
    /// - 後: 受け付けた要求の数。無ければ 0 @test(uring::rings_behave_like_linux) @test(uring::rings_move_bytes_like_linux)
    pub(super) fn ring_enter(&mut self, [descriptor, submit, wait, given, argument, size]: [u64; 6]) -> Result<u64, Failure> {
        let (fd, submit, wait, given) = (low32(descriptor), low32(submit), low32(wait), low32(given));
        if given & !KNOWN != 0 {
            return Err(Errno::Invalid.into());
        }
        if given & REGISTERED != 0 {
            // (輪の記述子は登録できないので、表は空)
            return Err(if fd >= REGISTRY { Errno::Invalid.into() } else { Errno::BadDescriptor.into() });
        }
        let number = self.ring_number(fd.cast_signed())?;
        let caller = self.number;
        let instance = self.rings.get_mut(number).ok_or(state("輪が無い"))?;
        let single = instance.flags & flags::SINGLE_ISSUER != 0;
        let mut accepted = 0_u32;
        let mut killed = None;
        if submit > 0 {
            if single && instance.submitter != caller {
                return Err(Errno::Exists.into());
            }
            let keep_going = instance.flags & flags::SUBMIT_ALL != 0;
            let count = submit.min(instance.ring.waiting(&mut Window { space: &mut self.memory.space, number })?);
            while accepted < count {
                let instance = self.rings.get_mut(number).ok_or(state("輪が無い"))?;
                let entry = match instance.ring.take(&mut Window { space: &mut self.memory.space, number })? {
                    Taken::Entry(entry) => entry,
                    Taken::Dropped => break,
                };
                accepted = accepted.saturating_add(1);
                let (completion, stop) = match judge(&entry) {
                    Verdict::Done { completion, quiet } => ((!quiet).then_some(completion), false),
                    Verdict::Perform { operation, user_data, quiet } => {
                        let Performed { result, killed: signal } = self.ring_perform(operation)?;
                        killed = killed.or(signal);
                        ((!quiet || result < 0).then_some(Completion { user_data, result, flags: 0 }), false)
                    }
                    Verdict::Refused(completion) => (Some(completion), !keep_going),
                    Verdict::Unheld(opcode) => return Err(Failure::Unsupported(Case::RingOperation(opcode))),
                };
                if let Some(completion) = completion {
                    let instance = self.rings.get_mut(number).ok_or(state("輪が無い"))?;
                    instance.ring.post(&mut Window { space: &mut self.memory.space, number }, completion)?;
                }
                if stop {
                    break;
                }
            }
            // (シグナルで終わるのは、受け付けた要求を全て行ってから)
            if let Some(signal) = killed {
                return Err(Failure::Killed(signal));
            }
            if accepted != submit {
                return Ok(accepted.into());
            }
        }
        if given & GET_EVENTS != 0 {
            let waited = self.ring_wait(number, wait, given & EXTENDED != 0, (argument, size));
            match waited {
                Ok(()) => {}
                Err(Failure::Errno(_)) if accepted > 0 => {}
                Err(other) => return Err(other),
            }
        }
        Ok(accepted.into())
    }

    /// 溢れた答えを出し直し、`wanted` 個の答えがそろっているか確かめる。
    ///
    /// # 契約
    /// - 拒む: 追加の引数の長さか詰め物が違えば EINVAL、読めなければ EFAULT。そろっていなければ扱わない使い方
    /// - 後: 答えは `wanted` 個 (輪の大きさまで) ある @test(uring::rings_behave_like_linux)
    fn ring_wait(&mut self, number: u64, wanted: u32, extended: bool, (argument, size): (u64, u64)) -> Result<(), Failure> {
        if extended {
            if usize::try_from(size) != Ok(EXTENDED_ARGUMENT) {
                return Err(Errno::Invalid.into());
            }
            let bytes = self.read_all(argument, EXTENDED_ARGUMENT)?;
            if bytes.get(12..16) != Some(&[0; 4]) {
                return Err(Errno::Invalid.into());
            }
        }
        let instance = self.rings.get_mut(number).ok_or(state("輪が無い"))?;
        let mut window = Window { space: &mut self.memory.space, number };
        instance.ring.flush(&mut window)?;
        let wanted = wanted.min(instance.ring.layout().completions());
        if instance.ring.ready(&mut window)? < wanted {
            return Err(Failure::Unsupported(Case::RingWait));
        }
        Ok(())
    }
}
