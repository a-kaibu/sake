//! dyld の読み込み済みの像の一覧と `dlsym`、`uname`。
//!
//! Mach-O の像は実行ファイルだけ (libSystem は自前のコードの頁で、Mach-O の見出しを持たない)。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::accounts::{self, Lookup, Room};
use sake_mac_core::identity;
use sake_process::input::Input;

use super::super::{Service, Stop};
use crate::end::Case;

/// `RTLD_DEFAULT`。
const ANY_IMAGE: u64 = (-2_i64).cast_unsigned();
/// 名前として読む長さ。
const NAME: usize = 1024;

/// 読み込んだ像と、名前で引ける関数。
#[derive(Debug, Default)]
pub struct Loaded {
    /// 実行ファイルの Mach-O の見出しの番地。
    pub header: u64,
    /// 実行ファイルをずらした量。
    pub slide: u64,
    /// libSystem の名前と番地。
    pub exports: Vec<(&'static [u8], u64)>,
    /// `_dyld_get_image_name` が返した文字列。
    pub name: Option<u64>,
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// `_dyld_get_image_name(index)`。
    pub(super) fn image_name(&mut self, index: u64) -> Result<u64, Stop> {
        if index != 0 {
            return Ok(0);
        }
        if let Some(at) = self.libc.loaded.name {
            return Ok(at);
        }
        let mut path = self.libc.executable.clone();
        path.push(0);
        let at = self.allocate(sake_mem::guest::len64(path.len()))?;
        if at == 0 {
            return Err(Stop::Unmeasured(Case::Heap));
        }
        self.store(at, &path)?;
        self.libc.loaded.name = Some(at);
        Ok(at)
    }

    /// `dlsym(handle, name)`。libSystem に無い名前は、macOS にあるかもしれないので確かめていない。
    pub(super) fn symbol(&mut self, handle: u64, name: u64) -> Result<u64, Stop> {
        if handle != ANY_IMAGE {
            return Err(Stop::Unmeasured(Case::Address));
        }
        let mut symbol = b"_".to_vec();
        symbol.extend(self.string(name, NAME)?);
        let found = self.libc.loaded.exports.iter().find(|(known, _)| *known == symbol);
        found.map(|(_, at)| *at).ok_or(Stop::Unmeasured(Case::Command))
    }

    /// `gethostname(name, length)`。
    pub(super) fn host_name(&mut self, at: u64, length: u64) -> Result<u64, Stop> {
        self.store(at, &identity::hostname(length))?;
        Ok(0)
    }

    /// `getpwuid_r(uid, pwd, buffer, size, result)`: 利用者が居なければ `result` に 0 を置いて 0 を返し、入れ物が
    /// 小さければ ERANGE を返す。
    pub(super) fn password_entry(&mut self, uid: u64, (entry, buffer): (u64, u64), (size, result): (u64, u64)) -> Result<u64, Stop> {
        let identity = self.files.identity();
        let found = accounts::account(Lookup { asked: sake_num::Clamped::clamped(uid & 0xFFFF_FFFF), user: identity.user, group: identity.group });
        let written = found.map(|account| accounts::written(&account, Room { at: buffer, size }));
        match written {
            Some(Some(done)) => {
                self.store(buffer, &done.strings)?;
                self.store(entry, &done.entry)?;
                self.store(result, &entry.to_le_bytes())?;
                Ok(0)
            }
            Some(None) => {
                self.store(result, &0u64.to_le_bytes())?;
                Ok(accounts::TOO_SMALL.into())
            }
            None => {
                self.store(result, &0u64.to_le_bytes())?;
                Ok(0)
            }
        }
    }

    /// `uname(name)`。
    pub(super) fn host_names(&mut self, at: u64) -> Result<u64, Stop> {
        self.store(at, &identity::utsname())?;
        Ok(0)
    }
}
