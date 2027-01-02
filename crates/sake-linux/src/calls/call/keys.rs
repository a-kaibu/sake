//! 保護の鍵 (pkeys) の呼び出し。この機械の CPU に鍵は無い (`PKU` が無い) ので、本物の鍵の無い機械と同じく答える。

use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_linux_core::remap::{self, Stretch};

use super::super::{Failure, Service};
use crate::errno::Errno;
use crate::input::Input;

/// `PKEY_DISABLE_ACCESS` と `PKEY_DISABLE_WRITE`。
const ACCESS: u64 = 0b11;

/// 保護の鍵の呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyCall {
    /// `pkey_mprotect`。
    Protect,
    /// `pkey_alloc`。
    Allocate,
    /// `pkey_free`。
    Free,
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// 保護の鍵の呼び出し。
    ///
    /// # 契約
    /// - 拒む: `pkey_alloc` の知らない旗と権限は EINVAL、そうでなければ ENOSPC。`pkey_free` と、鍵 -1 でない `pkey_mprotect` は EINVAL
    /// - 後: 鍵 -1 の `pkey_mprotect` は mprotect と同じ @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.memory — mprotect と同じ
    pub(in crate::calls) fn protection_key(&mut self, call: KeyCall, [first, second, third, fourth]: [u64; 4]) -> Result<u64, Failure> {
        match call {
            KeyCall::Allocate => Err(if first != 0 || second & !ACCESS != 0 { Errno::Invalid } else { Errno::NoSpace }.into()),
            KeyCall::Free => Err(Errno::Invalid.into()),
            // (鍵は 32 ビットの `int`)
            KeyCall::Protect if fourth.to_le_bytes().starts_with(&[0xff; 4]) => self.memory.protect(first, second, third),
            // (持っていない鍵は、範囲と権限の確かめの後で断る)
            KeyCall::Protect => match remap::protecting(Stretch { at: self.abi.untagged(first), length: second }, third)? {
                None => Ok(0),
                Some(_) => Err(Errno::Invalid.into()),
            },
        }
    }
}
