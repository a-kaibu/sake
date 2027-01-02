//! capget(2)・capset(2)。

use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_linux_core::capability::{self, Bearer, Change, PREFERRED, Version};
use sake_mem::guest::len64;

use super::{Failure, Outcome, Service};
use crate::end::Case;
use crate::errno::Errno;
use crate::input::Input;

/// `struct __user_cap_header_struct` の `pid` の位置。
const PID: u64 = 4;

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// `at` の 32 ビット。読めなければ EFAULT。
    fn capability_word(&mut self, at: u64) -> Result<u32, Failure> {
        let mut word = [0; 4];
        if !self.abi.reaches(at, 4) || self.memory.copy_in(at, &mut word)? < 4 {
            return Err(Errno::BadAddress.into());
        }
        Ok(u32::from_le_bytes(word))
    }

    /// `header` の版。知らない版なら、代わりの版を書いて `None`。
    fn capability_version(&mut self, header: u64) -> Result<Option<Version>, Failure> {
        let number = self.capability_word(header)?;
        let version = Version::of(number);
        if version.is_none() {
            let preferred = PREFERRED.to_le_bytes();
            if !self.abi.reaches(header, 4) || self.memory.copy_out(header, &preferred)? < 4 {
                return Err(Errno::BadAddress.into());
            }
        }
        Ok(version)
    }

    /// capget(2)。相手のスレッドの権限は、呼んだプロセスの外を見る所で調べる。
    ///
    /// # 契約
    /// - 拒む: 知らない版は、場所があれば EINVAL。番号が負なら EINVAL、読めなければ EFAULT
    /// - 後: `data` が 0 なら書かずに 0 @test(runtime_calls_match_linux)
    pub(super) fn capget(&mut self, header: u64, data: u64) -> Result<Outcome, Failure> {
        let Some(version) = self.capability_version(header)? else {
            return if data == 0 { Ok(Outcome::Answer(0)) } else { Err(Errno::Invalid.into()) };
        };
        if data == 0 {
            return Ok(Outcome::Answer(0));
        }
        let pid = self.capability_word(header.wrapping_add(PID))?;
        if pid.cast_signed() < 0 {
            return Err(Errno::Invalid.into());
        }
        let thread = if pid == 0 { self.number } else { self.target(pid) };
        Ok(Outcome::Capabilities { thread, version, data })
    }

    /// capset(2)。呼んだスレッドだけを指せる。
    ///
    /// # 契約
    /// - 拒む: 知らない版は EINVAL、他のスレッドと今より広い集まりは EPERM、読めなければ EFAULT。一部の権限だけを持つ形は扱わない使い方
    /// - 後: 今と同じ集まりなら 0 @test(runtime_calls_match_linux)
    pub(super) fn capset(&mut self, header: u64, data: u64) -> Result<u64, Failure> {
        let Some(version) = self.capability_version(header)? else { return Err(Errno::Invalid.into()) };
        let pid = self.capability_word(header.wrapping_add(PID))?;
        if pid != 0 && self.target(pid) != self.number {
            return Err(Errno::NotPermitted.into());
        }
        let mut bytes = vec![0; version.length()];
        if !self.abi.reaches(data, len64(bytes.len())) || self.memory.copy_in(data, &mut bytes)? < bytes.len() {
            return Err(Errno::BadAddress.into());
        }
        let user = self.identity().user.number();
        let named = self.disk.users.number(self.process.number()).is_some();
        let held = capability::holding(Bearer { capable: self.disk.users.capable(self.process.number()), user, named });
        match capability::change(held, capability::requested(&bytes)) {
            Change::Same => Ok(0),
            Change::Forbidden => Err(Errno::NotPermitted.into()),
            Change::Partial => Err(Failure::Unsupported(Case::Capabilities)),
        }
    }
}
