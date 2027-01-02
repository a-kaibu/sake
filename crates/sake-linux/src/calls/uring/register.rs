//! io_uring_register(2)。

use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_linux_core::uring::{flags, probe};

use crate::calls::{Failure, Service};
use crate::end::{Case, state};
use crate::errno::Errno;
use crate::input::Input;
use super::pbuf;
use super::state::Window;

/// `IORING_REGISTER_USE_REGISTERED_RING`。
const BY_REGISTERED: u32 = 1 << 31;
/// 6.8 の登録の操作の数 (`IORING_REGISTER_LAST`)。
const OPERATIONS: u32 = 27;
/// `IORING_REGISTER_BUFFERS`。
const BUFFERS: u32 = 0;
/// `IORING_UNREGISTER_BUFFERS`。
const NO_BUFFERS: u32 = 1;
/// `IORING_REGISTER_FILES`。
const FILES: u32 = 2;
/// `IORING_UNREGISTER_FILES`。
const NO_FILES: u32 = 3;
/// `IORING_REGISTER_FILE_ALLOC_RANGE`。
const ALLOC_RANGE: u32 = 25;
/// `IORING_REGISTER_FILES_UPDATE`。
const UPDATE_FILES: u32 = 6;
/// `IORING_REGISTER_EVENTFD`。
const EVENTFD: u32 = 4;
/// `IORING_UNREGISTER_EVENTFD`。
const NO_EVENTFD: u32 = 5;
/// `IORING_REGISTER_PROBE`。
const PROBE: u32 = 8;
/// 尋ねられる操作の数の上限。
const MOST_PROBED: u32 = 256;

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// io_uring_register(2)。
    ///
    /// # 契約
    /// - 拒む: Linux の順に、EINVAL・EBADF・EOPNOTSUPP・EEXIST。`PROBE` の他の操作は扱わない使い方
    /// - 後: `PROBE` は、行える操作の一覧を書いて 0 @test(uring::rings_behave_like_linux)
    pub(super) fn ring_register(&mut self, fd: i32, asked: u32, argument: u64, count: u32) -> Result<u64, Failure> {
        let operation = asked & !BY_REGISTERED;
        if operation >= OPERATIONS {
            return Err(Errno::Invalid.into());
        }
        if asked & BY_REGISTERED != 0 {
            // (輪の記述子は登録できないので、表は空)
            return Err(if fd.cast_unsigned() >= 16 { Errno::Invalid.into() } else { Errno::BadDescriptor.into() });
        }
        let number = self.ring_number(fd)?;
        let instance = self.rings.get(number).ok_or(state("輪が無い"))?;
        if instance.flags & flags::SINGLE_ISSUER != 0 && instance.submitter != self.number {
            return Err(Errno::Exists.into());
        }
        match operation {
            PROBE => self.probe(argument, count),
            BUFFERS => self.register_buffers(number, argument, count),
            NO_BUFFERS => self.unregister_buffers(number, argument, count),
            FILES => self.register_files(number, argument, count),
            NO_FILES => self.unregister_files(number, argument, count),
            UPDATE_FILES => self.update_files(number, argument, count),
            ALLOC_RANGE => self.restrict_allocation(number, argument, count),
            EVENTFD => self.register_eventfd(number, argument, count),
            NO_EVENTFD => self.unregister_eventfd(number, argument, count),
            pbuf::REGISTER | pbuf::UNREGISTER | pbuf::STATUS => self.ring_buffer_ring(number, operation, argument, count),
            other => Err(Failure::Unsupported(Case::RingRegister(other))),
        }
    }

    /// `IORING_REGISTER_EVENTFD`。
    ///
    /// # 契約
    /// - 拒む: `count` が 1 でなければ EINVAL、登録済みなら EBUSY、読めなければ EFAULT、開いていなければ EBADF、eventfd でなければ EINVAL
    /// - 後: 後で置く答えを知らせる @test(uring::rings_signal_event_counters_like_linux)
    fn register_eventfd(&mut self, number: u64, argument: u64, count: u32) -> Result<u64, Failure> {
        if count != 1 {
            return Err(Errno::Invalid.into());
        }
        if self.rings.get(number).ok_or(state("輪が無い"))?.eventfd.is_some() {
            return Err(Errno::Busy.into());
        }
        let Some(bytes) = self.read_all(argument, 4)?.first_chunk::<4>().copied() else { return Err(state("読んだ長さが違う").into()) };
        let held = self.disk.files.hold_counter(i32::from_le_bytes(bytes)).map_err(crate::calls::files::failure)?;
        let instance = self.rings.get_mut(number).ok_or(state("輪が無い"))?;
        // (登録より前の答えは知らせない)
        instance.ring.announce(&mut Window { space: &mut self.memory.space, number })?;
        instance.eventfd = Some(held);
        Ok(0)
    }

    /// `IORING_UNREGISTER_EVENTFD`。
    ///
    /// # 契約
    /// - 拒む: `argument` か `count` が 0 でなければ EINVAL、登録していなければ ENXIO
    /// - 後: 知らせない @test(uring::rings_signal_event_counters_like_linux)
    fn unregister_eventfd(&mut self, number: u64, argument: u64, count: u32) -> Result<u64, Failure> {
        if argument != 0 || count != 0 {
            return Err(Errno::Invalid.into());
        }
        let held = self.rings.get_mut(number).ok_or(state("輪が無い"))?.eventfd.take().ok_or(Errno::NothingThere)?;
        self.disk.files.unhold(held).map_err(crate::calls::files::failure)?;
        Ok(0)
    }

    /// `IORING_REGISTER_PROBE`。
    ///
    /// # 契約
    /// - 拒む: `argument` が 0 か `count` が 256 を超えるか、並びが 0 でなければ EINVAL。読み書きできなければ EFAULT
    /// - 後: 並びに、行える操作 @test(uring::rings_behave_like_linux)
    fn probe(&mut self, argument: u64, count: u32) -> Result<u64, Failure> {
        if argument == 0 || count > MOST_PROBED {
            return Err(Errno::Invalid.into());
        }
        let size = usize::try_from(u64::from(count).saturating_mul(8).saturating_add(16)).map_err(|_| Errno::Invalid)?;
        if self.read_all(argument, size)?.iter().any(|byte| *byte != 0) {
            return Err(Errno::Invalid.into());
        }
        self.write_all(argument, &probe(count))?;
        Ok(0)
    }
}
