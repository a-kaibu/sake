//! 記述子を置く (`SetNamedSecurityInfo`・`SetSecurityInfo`)。

use sake_advapi32_core::access::Desired;
use sake_advapi32_core::account::{Account, USER_NAME};
use sake_advapi32_core::acl::memory::valid_acl;
use sake_advapi32_core::cases::Advapi32Case;
use sake_advapi32_core::inherit::{Ace, Node, Protection, Record, listed};
use sake_advapi32_core::sid::memory::read_valid;
use sake_host::FoldedPath;
use sake_winapi::encoding::Encoding;
use sake_winapi::args::{Flags, Handle, Number, Psid};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{DACL, GROUP, Held, OWNER, PROTECTED, SACL, Securing, Stop, UNPROTECTED, finish, found, guest, held, kept, of_file, record, refused, told};

/// 置ける部分と、守りの指定。
const WRITABLE: u32 = OWNER | GROUP | DACL | SACL | PROTECTED | UNPROTECTED;

/// WRITE_DAC。
const WRITE_DAC: u32 = 0x4_0000;
/// WRITE_OWNER。
const WRITE_OWNER: u32 = 0x8_0000;

pub(super) const INVALID_OWNER: WinError = WinError::code::<1307>();
pub(super) const INVALID_ACL: WinError = WinError::code::<1336>();
pub(super) const NO_TOKEN: WinError = WinError::code::<1008>();
const NO_SECURITY: WinError = WinError::code::<1350>();

/// 付ける部分。
struct Change {
    /// 所有者の SID。
    owner: Option<Vec<u8>>,
    /// 組の SID。
    group: Option<Vec<u8>>,
    /// DACL。
    list: Option<Listed>,
}

/// 付ける DACL。
struct Listed {
    /// 項目。`None` は NULL の DACL。
    aces: Option<Vec<Ace>>,
    /// 守りの指定。
    protection: Protection,
}

/// 番地 `at` の SID。NULL は ERROR_INVALID_PARAMETER を戻り値にし、SID でないものは測っていない。
fn principal(state: &mut dyn Securing, at: Psid) -> Result<Vec<u8>, Stop> {
    if at.0 == 0 {
        return Err(told(WinError::INVALID_PARAMETER));
    }
    read_valid(&mut guest(state), at)?.ok_or_else(|| refused(Advapi32Case::InvalidSecuritySid))
}

/// 番地 `at` の一覧の項目。NULL は `None`。
fn given(state: &mut dyn Securing, at: Va) -> Result<Option<Vec<Ace>>, Stop> {
    if at.get() == 0 {
        return Ok(None);
    }
    let Some(acl) = valid_acl(&mut guest(state), at)? else { return Err(kept(INVALID_ACL)) };
    match listed(&acl) {
        Some(aces) => Ok(Some(aces)),
        None => Err(refused(Advapi32Case::AceWithData)),
    }
}

impl Change {
    /// `info` の指す、付ける部分を読む。NULL の所有者と組は ERROR_INVALID_PARAMETER、正しくない DACL は ERROR_INVALID_ACL を戻り値にする。
    fn read(state: &mut dyn Securing, Flags(info): Flags, (owner, group, dacl): (Psid, Psid, Va)) -> Result<Self, Stop> {
        let owner = if info & OWNER == 0 { None } else { Some(principal(state, owner)?) };
        let group = if info & GROUP == 0 { None } else { Some(principal(state, group)?) };
        let protection = if info & PROTECTED != 0 {
            Protection::Protected
        } else if info & UNPROTECTED != 0 {
            Protection::Unprotected
        } else {
            Protection::Kept
        };
        let list = if info & DACL == 0 { None } else { Some(Listed { aces: given(state, dacl)?, protection }) };
        Ok(Self { owner, group, list })
    }

    /// 所有者か組を付けるか。
    const fn owning(&self) -> bool {
        self.owner.is_some() || self.group.is_some()
    }

    /// `path` の記述子 `next` に付けて置く。相手に触れてよいかは呼び手が確かめる。
    ///
    /// 昇格していなければ所有者は利用者だけで、他は ERROR_INVALID_OWNER。成れば記述子を置いて下に受け継がせ、0 を返す。最後のエラーは
    /// DACL を付けたときだけ変わり、なりすましていれば ERROR_INVALID_PARAMETER、他は ERROR_NO_TOKEN (guest/namedsec.golden)。
    fn apply(self, state: &mut dyn Securing, path: &FoldedPath, mut next: Record) -> Result<Answer, Stop> {
        if let Some(owner) = self.owner {
            let user = Account::by_name(USER_NAME).map(Account::sid);
            if !state.elevated() && user.as_ref() != Some(&owner) {
                return Err(kept(INVALID_OWNER));
            }
            next.owner = owner;
        }
        if let Some(group) = self.group {
            next.group = group;
        }
        let unmeasured = || refused(Advapi32Case::UnmeasuredInheritance);
        let mut done = Answer::new(WinError::SUCCESS.number());
        if let Some(Listed { aces, protection }) = self.list {
            let above = path.parent().ok_or_else(unmeasured)?;
            let parent = record(state, &above, Node::Folder)?;
            next = next.with_dacl(aces.as_deref(), protection, &parent).ok_or_else(unmeasured)?;
            let error = if state.impersonating() { WinError::INVALID_PARAMETER } else { NO_TOKEN };
            done = Answer::fail(error, WinError::SUCCESS.number());
        }
        if state.files().set_security(path, next) { Ok(done) } else { Err(unmeasured()) }
    }
}

/// 利用者が `record` の対象に `right` を持つことを確かめる。持たないときの答えは測っていない。
fn entitled(state: &dyn Securing, record: &Record, right: Desired) -> Result<(), Stop> {
    if record.grants(right, state.elevated()) == Some(true) { Ok(()) } else { Err(refused(Advapi32Case::UnmeasuredAccess)) }
}

/// `SetNamedSecurityInfo(名前, 種類, 部分, 所有者, 組, DACL, SACL)` の引数。
type Named = (Va, Number, Flags, Psid, Psid, Va, Va);

/// A 版か W 版の `SetNamedSecurityInfo`。
fn setting_named(state: &mut dyn Securing, chars: Encoding, (name, kind, info, owner, group, dacl, sacl): Named) -> Result<Answer, Stop> {
    if name.get() == 0 {
        return Err(told(WinError::INVALID_PARAMETER));
    }
    of_file(kind, info, WRITABLE)?;
    if info.0 & (OWNER | GROUP | DACL | SACL) == 0 {
        return Err(told(WinError::ACCESS_DENIED));
    }
    let change = Change::read(state, info, (owner, group, dacl))?;
    if info.0 & SACL != 0 {
        // 昇格したときは SACL を置けるが、置いた後の答えは測っていない。
        return Err(if state.elevated() || sacl.get() != 0 { refused(Advapi32Case::OtherSecurityPart) } else { told(WinError::PRIVILEGE_NOT_HELD) });
    }
    let (path, node) = found(state, chars, name)?;
    let next = record(state, &path, node)?;
    if change.owning() {
        entitled(state, &next, Desired(WRITE_OWNER))?;
    }
    if change.list.is_some() {
        entitled(state, &next, Desired(WRITE_DAC))?;
    }
    change.apply(state, &path, next)
}

/// `SetNamedSecurityInfoA(名前, 種類, 部分, 所有者, 組, DACL, SACL)`。
///
/// # 契約
/// - 拒む: 触れない番地は `Fault`、ファイルの他の種類の対象、ラベル、昇格したときの SACL、判定や継承を測っていないものは `Refused`
/// - 後: NULL の名前は ERROR_INVALID_PARAMETER、付ける部分が無ければ ERROR_ACCESS_DENIED。NULL の所有者と組は
///   ERROR_INVALID_PARAMETER、正しくない DACL は ERROR_INVALID_ACL、昇格していないときの SACL は ERROR_PRIVILEGE_NOT_HELD。
///   昇格していなければ所有者は利用者だけで、他は ERROR_INVALID_OWNER。成れば記述子を置いて下に受け継がせ、0 を返す
///   @test(what_is_set_is_read_back) @test(sake::guests namedsec::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn set_named_security_info_a<S: Securing>(mut state: S, args: Named) -> Result<Answer, Halt> {
    finish(setting_named(&mut state, Encoding::Ansi, args))
}

/// `SetNamedSecurityInfoW`。
///
/// # 契約
/// - 後: 名前が UTF-16 の [`set_named_security_info_a`] @test(what_is_set_is_read_back) @test(sake::guests namedsec::the_default_host_matches_windows)
///
/// # Errors
///
/// [`set_named_security_info_a`] と同じ。
pub fn set_named_security_info_w<S: Securing>(mut state: S, args: Named) -> Result<Answer, Halt> {
    finish(setting_named(&mut state, Encoding::Wide, args))
}

/// `SetSecurityInfo(ハンドル, 種類, 部分, 所有者, 組, DACL, SACL)` の引数。
type Handled = (Handle, Number, Flags, Psid, Psid, Va, Va);

/// `SetSecurityInfo`。
fn setting_handled(state: &mut dyn Securing, (handle, kind, info, owner, group, dacl, _sacl): Handled) -> Result<Answer, Stop> {
    if handle.0 == 0 {
        return Err(told(WinError::INVALID_HANDLE));
    }
    of_file(kind, info, WRITABLE)?;
    let change = Change::read(state, info, (owner, group, dacl))?;
    if info.0 & SACL != 0 {
        return Err(kept(WinError::ACCESS_DENIED));
    }
    match held(state, handle) {
        Held::Nothing => Err(kept(WinError::INVALID_HANDLE)),
        Held::Event => Err(kept(NO_SECURITY)),
        Held::Other => Err(refused(Advapi32Case::OtherSecuredObject)),
        Held::File { path, node, rights } => {
            if (change.owning() && !rights.write_owner) || (change.list.is_some() && !(rights.write_dac && rights.read_control)) {
                return Err(kept(WinError::ACCESS_DENIED));
            }
            let next = record(state, &path, node)?;
            change.apply(state, &path, next)
        }
    }
}

/// `SetSecurityInfo(ハンドル, 種類, 部分, 所有者, 組, DACL, SACL)`。
///
/// # 契約
/// - 拒む: 触れない番地は `Fault`、ファイルの他の種類の対象、ラベル、ファイルでもイベントでもないもののハンドル、継承を測っていないものは
///   `Refused`
/// - 後: NULL のハンドルは ERROR_INVALID_HANDLE、知らない種類と NULL の所有者と組は ERROR_INVALID_PARAMETER、正しくない DACL は
///   ERROR_INVALID_ACL。開いていないハンドルは ERROR_INVALID_HANDLE、イベントは ERROR_NO_SECURITY_ON_OBJECT。SACL と、DACL を
///   READ_CONTROL と WRITE_DAC の無いハンドルで、所有者と組を WRITE_OWNER の無いハンドルで置くのは ERROR_ACCESS_DENIED
///   @test(rights_of_the_handle_decide) @test(sake::guests handlesec::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn set_security_info<S: Securing>(mut state: S, args: Handled) -> Result<Answer, Halt> {
    finish(setting_handled(&mut state, args))
}
