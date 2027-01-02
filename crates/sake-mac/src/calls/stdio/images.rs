//! dyld の読み込み済みの像の一覧と `dlsym`、`uname`。
//!
//! Mach-O の像は実行ファイルだけ (libSystem は自前のコードの頁で、Mach-O の見出しを持たない)。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::groups;
use sake_mac_core::accounts::{self, Lookup, Room, Runner};
use sake_mac_core::identity;
use sake_process::input::Input;

use super::super::{Service, Stop};
use crate::end::Case;

/// `RTLD_DEFAULT`。
const ANY_IMAGE: u64 = (-2_i64).cast_unsigned();
/// 名前として読む長さ。
const NAME: usize = 1024;

/// 読み込んだ像と、名前で引ける関数。
#[derive(Clone, Debug, Default)]
pub struct Loaded {
    /// 実行ファイルの Mach-O の見出しの番地。
    pub header: u64,
    /// 実行ファイルをずらした量。
    pub slide: u64,
    /// 実行ファイルが取り込んで、自前に無い名前。
    pub absent: Vec<sake_mac_core::bind::Absentee>,
    /// libSystem の名前と番地。
    pub exports: Vec<(&'static [u8], u64)>,
    /// `_dyld_get_image_name` が返した文字列。
    pub name: Option<u64>,
    /// 巻き戻しの表 (始めに要る時に読む)。
    pub unwind: Option<std::rc::Rc<Image>>,
}

/// 実行ファイルの巻き戻しの表の写し。
#[derive(Debug)]
pub struct Image {
    /// Mach-O の頭の番地。
    pub base: u64,
    /// `__unwind_info`。
    pub unwind_info: Vec<u8>,
    /// `__eh_frame` の番地と中身。
    pub eh_address: u64,
    pub eh_frame: Vec<u8>,
}

impl Image {
    /// 表を引く形。
    pub(super) fn tables(&self) -> sake_mac_unwind::Tables<'_> {
        let eh_frame = sake_mac_unwind::Section { data: &self.eh_frame, address: self.eh_address };
        sake_mac_unwind::Tables { base: self.base, unwind_info: &self.unwind_info, eh_frame }
    }
}

/// 名前か番号の引き当ての結果。
enum Found {
    /// 構造体と、それの指す文字列。
    Written { record: Vec<u8>, strings: Vec<u8> },
    /// 入れ物が小さい。
    Small,
    /// 居ない。
    Missing,
}

impl Found {
    /// 番号か名前で引いた利用者を `room` に置く形にする。
    fn account(found: Option<accounts::Account>, room: Room) -> Self {
        let Some(account) = found else { return Self::Missing };
        match accounts::written(&account, room) {
            Some(done) => Self::Written { record: done.entry, strings: done.strings },
            None => Self::Small,
        }
    }

    /// 名前で引いたグループを `room` に置く形にする。
    fn group(found: Option<groups::Group>, room: Room) -> Self {
        let Some(group) = found else { return Self::Missing };
        match groups::written(&group, room) {
            Some(done) => Self::Written { record: done.entry, strings: done.strings },
            None => Self::Small,
        }
    }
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
    pub(super) fn password_entry(&mut self, uid: u64, into: (u64, u64), room: (u64, u64)) -> Result<u64, Stop> {
        let identity = self.files.identity();
        let found = accounts::account(Lookup { asked: sake_num::Clamped::clamped(uid & 0xFFFF_FFFF), user: identity.user, group: identity.group });
        self.account_answered(found, into, room)
    }

    /// `getpwnam_r(name, pwd, buffer, size, result)`。
    pub(super) fn password_named(&mut self, name: u64, into: (u64, u64), room: (u64, u64)) -> Result<u64, Stop> {
        let identity = self.files.identity();
        let name = self.text(name)?;
        let found = accounts::named(&name, Runner { user: identity.user, group: identity.group });
        self.account_answered(found, into, room)
    }

    /// 引き当てた利用者を `struct passwd` にして書く。
    fn account_answered(&mut self, found: Option<accounts::Account>, (entry, buffer): (u64, u64), (size, result): (u64, u64)) -> Result<u64, Stop> {
        self.answered(Found::account(found, Room { at: buffer, size }), (entry, buffer), result)
    }

    /// `getgrnam_r(name, grp, buffer, size, result)`。
    pub(super) fn group_named(&mut self, name: u64, (entry, buffer): (u64, u64), (size, result): (u64, u64)) -> Result<u64, Stop> {
        let name = self.text(name)?;
        self.answered(Found::group(groups::group(&name), Room { at: buffer, size }), (entry, buffer), result)
    }

    /// 引き当ての答えを書く。居なければ `None`、入れ物が小さければ `Some(None)`、書くのは (構造体, 文字列)。
    fn answered(&mut self, found: Found, (entry, buffer): (u64, u64), result: u64) -> Result<u64, Stop> {
        match found {
            Found::Written { record, strings } => {
                self.store(buffer, &strings)?;
                self.store(entry, &record)?;
                self.store(result, &entry.to_le_bytes())?;
                Ok(0)
            }
            Found::Small => {
                self.store(result, &0u64.to_le_bytes())?;
                Ok(accounts::TOO_SMALL.into())
            }
            Found::Missing => {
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
