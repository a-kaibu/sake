//! ハンドルのキーを、使い方に要る権利を添えて引く。消したキーのハンドルは使えない (guest/regdead.golden)。

use sake_kernel32_core::handles::key::{KeyId, KeyRights};
use sake_kernel32_core::handles::{Handle, Object};
use sake_winapi::args::Hkey;
use sake_winapi::error::WinError;
use sake_winapi::step::Halt;

use crate::cases::RegistryCase;
use crate::keys::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, Keys, Opened, PREDEFINED_FIRST, Stop, refused};
use crate::tree::Root;

/// ERROR_KEY_DELETED
const KEY_DELETED: WinError = WinError::code::<1018>();

/// 呼び出しがハンドルに求める権利。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Need {
    /// 権利を問わない。
    Nothing,
    /// 値を読む。
    Query,
    /// 値を書く。
    Set,
    /// 子を並べる。
    Enumerate,
}

/// ハンドルを使えない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unusable {
    /// キーのハンドルでない。
    NotAKey,
    /// 権利が無い (ERROR_ACCESS_DENIED) か、消したキー (ERROR_KEY_DELETED)。
    Refused(WinError),
}

impl Unusable {
    /// 呼び出しが返すエラー。
    pub(crate) const fn error(self) -> WinError {
        match self {
            Unusable::NotAKey => WinError::INVALID_HANDLE,
            Unusable::Refused(error) => error,
        }
    }
}

/// ハンドルが指すもの。
struct Pointed {
    id: KeyId,
    rights: KeyRights,
    /// キーが消してあるか。
    deleted: bool,
}

/// `rights` で `need` の使い方ができるか。
const fn allows(rights: KeyRights, need: Need) -> bool {
    match need {
        Need::Nothing => true,
        Need::Query => rights.query(),
        Need::Set => rights.set(),
        Need::Enumerate => rights.enumerate(),
    }
}

impl Keys<'_> {
    /// ハンドルの指すキー。キーのハンドルでなければ `None`。
    ///
    /// # Errors
    ///
    /// HKEY_CURRENT_USER・HKEY_LOCAL_MACHINE 以外の予め決まったキー。
    fn pointed(&mut self, Hkey(handle): Hkey) -> Result<Option<Pointed>, Halt> {
        let root = match handle {
            HKEY_CURRENT_USER => Root::User,
            // 64 ビットのプロセスの既定の見え方は 64 ビットの方 (guest/x64guid.golden)。
            HKEY_LOCAL_MACHINE if self.wide => Root::Machine64,
            HKEY_LOCAL_MACHINE => Root::Machine,
            PREDEFINED_FIRST.. => return Err(refused(RegistryCase::OtherPredefinedKey)),
            _ => {
                let Some(Object::Key(id, rights)) = self.handles.get(Handle(handle)) else { return Ok(None) };
                return Ok(Some(Pointed { id, rights, deleted: self.registry.node(id).is_none() }));
            }
        };
        Ok(Some(Pointed { id: self.root(root), rights: KeyRights::ALL, deleted: false }))
    }

    /// `need` の使い方で引くハンドルのキー。権利は消してあるかより先に調べる。
    ///
    /// # 契約
    /// - 後: キーでないハンドルは [`Unusable::NotAKey`]、権利が無ければ ERROR_ACCESS_DENIED、消したキーは ERROR_KEY_DELETED の
    ///   [`Unusable::Refused`] @test(sake::guests regdead::the_default_host_matches_windows)
    ///
    /// # Errors
    ///
    /// HKEY_CURRENT_USER・HKEY_LOCAL_MACHINE 以外の予め決まったキー。
    pub(crate) fn lookup(&mut self, key: Hkey, need: Need) -> Result<Result<Opened, Unusable>, Halt> {
        Ok(match self.pointed(key)? {
            None => Err(Unusable::NotAKey),
            Some(Pointed { rights, .. }) if !allows(rights, need) => Err(Unusable::Refused(WinError::ACCESS_DENIED)),
            Some(Pointed { deleted: true, .. }) => Err(Unusable::Refused(KEY_DELETED)),
            Some(Pointed { id, rights, deleted: false }) => Ok(Opened { id, rights }),
        })
    }

    /// `need` の使い方で引くハンドルのキー。使えなければ [`Unusable::error`]。
    pub(crate) fn opened(&mut self, key: Hkey, need: Need) -> Result<Opened, Stop> {
        self.lookup(key, need)?.map_err(|unusable| Stop::Told(unusable.error()))
    }

    /// キーのハンドルか (消したキーのハンドルも含む)。
    ///
    /// # Errors
    ///
    /// HKEY_CURRENT_USER・HKEY_LOCAL_MACHINE 以外の予め決まったキー。
    pub(crate) fn is_key(&mut self, key: Hkey) -> Result<bool, Halt> {
        Ok(self.pointed(key)?.is_some())
    }
}
