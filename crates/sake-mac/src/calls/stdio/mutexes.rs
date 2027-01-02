//! `pthread_mutex_*` と `pthread_mutexattr_*`。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::mutex::{self, Held, Kind, Mutex};
use sake_process::input::Input;

use super::super::{Service, Stop};
use super::Done;
use crate::end::Case;

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    pub(super) fn mutex_at(&mut self, at: u64) -> Result<Option<Mutex>, Stop> {
        let bytes = self.take(at, mutex::BYTES)?;
        if bytes.len() < mutex::BYTES {
            return Err(Stop::Unmeasured(Case::Address));
        }
        Ok(Mutex::read(&bytes))
    }

    /// 属性の欄の種類。欄が無ければ (0 の番地) 普通。
    fn kind_at(&mut self, at: u64) -> Result<Option<Kind>, Stop> {
        if at == 0 {
            return Ok(Some(Kind::Normal));
        }
        let bytes = self.take(at, mutex::ATTRIBUTE_BYTES)?;
        Ok(mutex::kind_of(&bytes))
    }

    /// `pthread_mutexattr_init(attributes)`。
    pub(super) fn attributes_made(&mut self, at: u64) -> Result<u64, Stop> {
        self.store(at, &mutex::attributes(Kind::Normal))?;
        Ok(0)
    }

    /// `pthread_mutexattr_destroy(attributes)`。
    pub(super) fn attributes_gone(&mut self, at: u64) -> Result<u64, Stop> {
        if self.kind_at(at)?.is_none() || at == 0 {
            return Ok(u64::from(mutex::INVALID));
        }
        self.store(at, &[0; mutex::ATTRIBUTE_BYTES])?;
        Ok(0)
    }

    /// `pthread_mutexattr_settype(attributes, type)`。
    pub(super) fn attributes_typed(&mut self, at: u64, number: u64) -> Result<u64, Stop> {
        let [a, b, c, d, ..] = number.to_le_bytes();
        let kind = Kind::from_number(u64::from(u32::from_le_bytes([a, b, c, d])));
        let (Some(_), Some(kind)) = (self.kind_at(at)?, kind) else { return Ok(u64::from(mutex::INVALID)) };
        if at == 0 {
            return Ok(u64::from(mutex::INVALID));
        }
        self.store(at, &mutex::attributes(kind))?;
        Ok(0)
    }

    /// `pthread_mutex_init(mutex, attributes)`。
    pub(super) fn mutex_made(&mut self, at: u64, attributes: u64) -> Result<u64, Stop> {
        let Some(kind) = self.kind_at(attributes)? else { return Ok(u64::from(mutex::INVALID)) };
        self.store(at, &Mutex { kind, owner: 0, count: 0 }.written())?;
        Ok(0)
    }

    /// `pthread_mutex_destroy(mutex)`。
    pub(super) fn mutex_gone(&mut self, at: u64) -> Result<u64, Stop> {
        match self.mutex_at(at)? {
            None => Ok(u64::from(mutex::INVALID)),
            Some(held) if held.count != 0 => Ok(u64::from(mutex::BUSY)),
            Some(_) => {
                self.store(at, &[0; mutex::BYTES])?;
                Ok(0)
            }
        }
    }

    /// `pthread_mutex_lock(mutex)`。他が持っていれば、解けるまで待つ。
    pub(super) fn mutex_locked(&mut self, at: u64) -> Result<Done, Stop> {
        let Some(mutex) = self.mutex_at(at)? else { return Ok(Done::Value(u64::from(mutex::INVALID))) };
        match mutex.lock(self.current_thread()) {
            Ok(held) => {
                self.store(at, &held.written())?;
                Ok(Done::Value(0))
            }
            Err(Held::Wait) => Ok(Done::Blocked),
            Err(Held::Refused(error)) => Ok(Done::Value(u64::from(error))),
        }
    }

    /// `pthread_mutex_trylock(mutex)`。
    pub(super) fn mutex_tried(&mut self, at: u64) -> Result<u64, Stop> {
        let me = self.current_thread();
        self.mutex_changed(at, |mutex| mutex.try_lock(me))
    }

    /// `pthread_mutex_unlock(mutex)`。
    pub(super) fn mutex_unlocked(&mut self, at: u64) -> Result<u64, Stop> {
        let me = self.current_thread();
        self.mutex_changed(at, |mutex| mutex.unlock(me))
    }

    fn mutex_changed(&mut self, at: u64, change: impl FnOnce(Mutex) -> Result<Mutex, u8>) -> Result<u64, Stop> {
        let Some(mutex) = self.mutex_at(at)? else { return Ok(u64::from(mutex::INVALID)) };
        match change(mutex) {
            Ok(next) => {
                self.store(at, &next.written())?;
                Ok(0)
            }
            Err(error) => Ok(u64::from(error)),
        }
    }
}
