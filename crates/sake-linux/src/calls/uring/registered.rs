//! 登録した記述子: 表の登録と置き換えと解除、枠の番号を指す要求。

use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_linux_core::uring::{Asking, Operation, Registered, Span, admits};

use super::chain::Tag;
use super::naming::Fetched;
use super::perform::{Performed, negative};
use crate::calls::files::failure;
use crate::calls::{Failure, Service};
use crate::end::state;
use crate::errno::Errno;
use crate::input::Input;

/// 枠を空にする値。
const CLEARED: i32 = -1;
/// 枠を変えない値 (`IORING_REGISTER_FILES_SKIP`)。
const SKIPPED: i32 = -2;

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// `IORING_REGISTER_FILES`。
    ///
    /// # 契約
    /// - 拒む: Linux の順に、EFAULT・EBUSY・EINVAL・EMFILE・EBADF。途中で断れば何も持たない
    /// - 後: 枠ごとに開いたものを持つ @test(uring::rings_use_registered_files_like_linux)
    pub(super) fn register_files(&mut self, number: u64, argument: u64, count: u32) -> Result<u64, Failure> {
        if argument == 0 {
            return Err(Errno::BadAddress.into());
        }
        if self.rings.get(number).ok_or(state("輪が無い"))?.files.is_some() {
            return Err(Errno::Busy.into());
        }
        admits(Asking { count, limit: self.disk.files.descriptor_limit() })?;
        let mut slots = Vec::new();
        let mut refused = None;
        for index in 0..count {
            match self.slot_value(argument, index).and_then(|fd| self.held_slot(fd)) {
                Ok(held) => slots.push(held),
                Err(other) => {
                    refused = Some(other);
                    break;
                }
            }
        }
        let table = Registered::new(slots);
        if let Some(refused) = refused {
            for held in table.held() {
                self.disk.files.unhold(held).map_err(failure)?;
            }
            return Err(refused);
        }
        self.rings.get_mut(number).ok_or(state("輪が無い"))?.files = Some(table);
        Ok(0)
    }

    /// `IORING_UNREGISTER_FILES`。
    ///
    /// # 契約
    /// - 拒む: `argument` か `count` が 0 でなければ EINVAL、登録していなければ ENXIO
    /// - 後: 表は無く、持っていたものは放した @test(uring::rings_use_registered_files_like_linux)
    pub(super) fn unregister_files(&mut self, number: u64, argument: u64, count: u32) -> Result<u64, Failure> {
        if argument != 0 || count != 0 {
            return Err(Errno::Invalid.into());
        }
        let table = self.rings.get_mut(number).ok_or(state("輪が無い"))?.files.take().ok_or(Errno::NothingThere)?;
        for held in table.held() {
            self.disk.files.unhold(held).map_err(failure)?;
        }
        Ok(0)
    }

    /// `IORING_REGISTER_FILES_UPDATE`。
    ///
    /// # 契約
    /// - 拒む: Linux の順に、EINVAL・EFAULT・EOVERFLOW・ENXIO。一つも置き換えられなければ、その枠の EFAULT か EBADF
    /// - 後: 置き換えた (変えないと指定した枠を含む) 枠の数 @test(uring::rings_use_registered_files_like_linux)
    pub(super) fn update_files(&mut self, number: u64, argument: u64, count: u32) -> Result<u64, Failure> {
        if count == 0 {
            return Err(Errno::Invalid.into());
        }
        let (offset, reserved, data) = self.ring_words(argument)?;
        if reserved != 0 {
            return Err(Errno::Invalid.into());
        }
        if offset.checked_add(count).is_none() {
            return Err(Errno::Overflow.into());
        }
        let table = self.rings.get(number).ok_or(state("輪が無い"))?.files.as_ref().ok_or(Errno::NothingThere)?;
        table.check(Span { offset, count })?;
        let mut done = 0_u32;
        while done < count {
            if let Err(refused) = self.update_slot(number, offset.saturating_add(done), data, done) {
                return if done > 0 { Ok(done.into()) } else { Err(refused) };
            }
            done = done.saturating_add(1);
        }
        Ok(done.into())
    }

    /// `IORING_REGISTER_FILE_ALLOC_RANGE`。
    ///
    /// # 契約
    /// - 拒む: Linux の順に、EINVAL・EFAULT・EOVERFLOW・EINVAL
    /// - 後: 空きを選ぶ要求は範囲の中から選ぶ @test(uring::rings_open_into_slots_like_linux)
    pub(super) fn restrict_allocation(&mut self, number: u64, argument: u64, count: u32) -> Result<u64, Failure> {
        if argument == 0 || count != 0 {
            return Err(Errno::Invalid.into());
        }
        let (offset, length, reserved) = self.ring_words(argument)?;
        if offset.checked_add(length).is_none() {
            return Err(Errno::Overflow.into());
        }
        if reserved != 0 {
            return Err(Errno::Invalid.into());
        }
        let span = Span { offset, count: length };
        // (表の無い輪は、枠が 0 個の表と同じに確かめる)
        match self.rings.get_mut(number).ok_or(state("輪が無い"))?.files.as_mut() {
            Some(table) => table.restrict(span)?,
            None => Registered::new(Vec::new()).check(span)?,
        }
        Ok(0)
    }

    /// 番地 `at` の、32 ビットの語 2 つと 64 ビットの語 1 つ。
    fn ring_words(&mut self, at: u64) -> Result<(u32, u32, u64), Failure> {
        let bytes = self.read_all(at, 16)?;
        let [first, second] = [0, 4].map(|from| bytes.get(from..).and_then(<[u8]>::first_chunk::<4>).map(|word| u32::from_le_bytes(*word)));
        let wide = bytes.get(8..).and_then(<[u8]>::first_chunk::<8>).map(|word| u64::from_le_bytes(*word));
        let (Some(first), Some(second), Some(wide)) = (first, second, wide) else { return Err(state("読んだ長さが違う").into()) };
        Ok((first, second, wide))
    }

    /// 枠 `slot` を、`data` の並びの `index` 番目の値に置き換える。新しい記述子が使えなければ、枠は空になる。
    fn update_slot(&mut self, number: u64, slot: u32, data: u64, index: u32) -> Result<(), Failure> {
        let fd = self.slot_value(data, index)?;
        if fd == SKIPPED {
            return Ok(());
        }
        self.replace_slot(number, slot, None)?;
        let held = self.held_slot(fd)?;
        self.replace_slot(number, slot, held)
    }

    /// 枠 `slot` の中身を `value` にして、前の中身を放す。
    fn replace_slot(&mut self, number: u64, slot: u32, value: Option<u64>) -> Result<(), Failure> {
        let table = self.rings.get_mut(number).ok_or(state("輪が無い"))?.files.as_mut().ok_or(state("登録の表が無い"))?;
        if let Some(previous) = table.replace(slot, value) {
            self.disk.files.unhold(previous).map_err(failure)?;
        }
        Ok(())
    }

    /// 番地 `at` の記述子の並びの `index` 番目。
    fn slot_value(&mut self, at: u64, index: u32) -> Result<i32, Failure> {
        let bytes = self.read_all(at.saturating_add(u64::from(index).saturating_mul(4)), 4)?;
        let Some(word) = bytes.first_chunk::<4>() else { return Err(state("読んだ長さが違う").into()) };
        Ok(i32::from_le_bytes(*word))
    }

    /// 枠に置くために、記述子 `fd` の開いたものを持つ。`-1` は空の枠。
    fn held_slot(&mut self, fd: i32) -> Result<Option<u64>, Failure> {
        if fd == CLEARED {
            return Ok(None);
        }
        self.disk.files.hold_registrable(fd).map(Some).map_err(failure)
    }

    /// 登録した表の枠を指す要求を行う。空の枠と表の外は EBADF。
    ///
    /// # 契約
    /// - 拒む: [`Service::ring_perform`] と同じ
    /// - 後: 貸し出した記述子は片付けた @test(uring::rings_use_registered_files_like_linux)
    pub(super) fn ring_fixed(&mut self, number: u64, operation: Operation, asked: (Tag, &Fetched)) -> Result<Performed, Failure> {
        let table = self.rings.get(number).ok_or(state("輪が無い"))?.files.as_ref();
        let Some(held) = operation.descriptor().and_then(|index| table.and_then(|table| table.get(index))) else { return Ok(Performed::answered(negative(Errno::BadDescriptor))) };
        let lent = self.disk.files.lend(held).map_err(failure)?;
        let performed = self.ring_perform(number, operation.redirected(lent), asked);
        self.disk.files.unlend().map_err(failure)?;
        performed
    }
}
