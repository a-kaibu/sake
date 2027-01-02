//! `pthread_rwlock_*`。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::mutex;
use sake_mac_core::rwlock::{self, Rwlock, Taken};
use sake_process::input::Input;

use super::super::{Service, Stop};
use super::Done;
use crate::end::Case;

/// 掛け方。
#[derive(Clone, Copy)]
pub(super) enum Want {
    Read,
    Write,
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    fn rwlock_at(&mut self, at: u64) -> Result<Option<Rwlock>, Stop> {
        let bytes = self.take(at, rwlock::BYTES)?;
        if bytes.len() < rwlock::BYTES {
            return Err(Stop::Unmeasured(Case::Address));
        }
        Ok(Rwlock::read(&bytes))
    }

    /// `pthread_rwlock_init(rwlock, attributes)`。属性は無しだけ。
    pub(super) fn rwlock_made(&mut self, at: u64, attributes: u64) -> Result<u64, Stop> {
        if attributes != 0 {
            return Err(Stop::Unmeasured(Case::Locking));
        }
        self.store(at, &Rwlock::default().written())?;
        Ok(0)
    }

    /// `pthread_rwlock_destroy(rwlock)`。
    pub(super) fn rwlock_gone(&mut self, at: u64) -> Result<u64, Stop> {
        match self.rwlock_at(at)? {
            Some(lock) if lock.free() => {
                self.store(at, &[0; rwlock::BYTES])?;
                Ok(0)
            }
            _ => Err(Stop::Unmeasured(Case::Locking)),
        }
    }

    /// `pthread_rwlock_rdlock` と `pthread_rwlock_wrlock`。他が持っていれば、解けるまで待つ。
    pub(super) fn rwlock_locked(&mut self, at: u64, want: Want) -> Result<Done, Stop> {
        let Some(lock) = self.rwlock_at(at)? else { return Ok(Done::Value(u64::from(mutex::INVALID))) };
        let me = self.current_thread();
        let taken = match want {
            Want::Read => lock.read_by(me),
            Want::Write => lock.write_by(me),
        };
        let (next, done) = match taken {
            Taken::Held(next) => (next, Done::Value(0)),
            Taken::Wait(next) => (next, Done::Blocked),
            Taken::Again => return Err(Stop::Unmeasured(Case::Locking)),
        };
        self.store(at, &next.written())?;
        Ok(done)
    }

    /// `pthread_rwlock_unlock(rwlock)`。
    pub(super) fn rwlock_unlocked(&mut self, at: u64) -> Result<u64, Stop> {
        let me = self.current_thread();
        let next = self.rwlock_at(at)?.and_then(|lock| lock.released(me)).ok_or(Stop::Unmeasured(Case::Locking))?;
        self.store(at, &next.written())?;
        Ok(0)
    }
}
