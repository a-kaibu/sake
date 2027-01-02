//! 記述子を丸ごと受け渡す (`GetFileSecurity`・`SetFileSecurity`)。
//!
//! 名前で付ける関数と違い、置いた DACL はそのまま残る。親から項目を足さず、下にも伝えない。継承の印は、記述子の制御の語が
//! SE_DACL_AUTO_INHERIT_REQ と SE_DACL_AUTO_INHERITED の両方を持つときだけ付く (guest/getsec.golden)。

use sake_advapi32_core::access::Desired;
use sake_advapi32_core::account::{Account, USER_NAME};
use sake_advapi32_core::acl::memory::valid_acl;
use sake_advapi32_core::cases::Advapi32Case;
use sake_advapi32_core::descriptor::calls::Described;
use sake_advapi32_core::descriptor::{At, List, Principal, REVISION};
use sake_advapi32_core::inherit::{Ace, FILES, Inheriting, Node, Parts, Record, listed};
use sake_advapi32_core::sid::memory::read_valid;
use sake_host::{HostPath, ListedKind, StorageError};
use sake_winapi::args::{Flags, Handle, Number, Psid};
use sake_winapi::encoding::Encoding;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt};

use super::setting::{INVALID_ACL, INVALID_OWNER};
use super::{DACL, GROUP, LABEL, OWNER, SACL, Securing, Stop, finish, guest, record, refused};
use crate::volume::Kind;

/// WRITE_DAC。
const WRITE_DAC: u32 = 0x4_0000;
/// WRITE_OWNER。
const WRITE_OWNER: u32 = 0x8_0000;
/// SE_DACL_AUTO_INHERIT_REQ と SE_DACL_AUTO_INHERITED。
const AUTOMATIC: u16 = 0x0500;
/// SE_DACL_PROTECTED。
const PROTECTED_LIST: u16 = 0x1000;

/// FALSE を返し、最後のエラーを `error` にする答え。
const fn fails(error: WinError) -> Stop {
    Stop::Told(Answer::fail(error, 0))
}

/// 名前 `name` のファイルかフォルダーと、引くか置く部分 `info` を確かめる。順は、NULL と空の名前 (ERROR_INVALID_NAME)、部分が無い
/// (ERROR_ACCESS_DENIED)、名前の誤り、SACL (ERROR_PRIVILEGE_NOT_HELD)。
fn asked(state: &mut dyn Securing, chars: Encoding, name: Va, Flags(info): Flags) -> Result<(HostPath, Node), Stop> {
    let empty = name.get() == 0
        || match chars {
            Encoding::Ansi => guest(state).read::<1>(name)? == [0],
            Encoding::Wide => guest(state).read::<2>(name)? == [0; 2],
        };
    if empty {
        return Err(fails(WinError::INVALID_NAME));
    }
    if info == 0 {
        return Err(fails(WinError::ACCESS_DENIED));
    }
    let seen = state.seen(name, chars)?.map_err(fails)?;
    if info & SACL != 0 {
        return Err(fails(WinError::PRIVILEGE_NOT_HELD));
    }
    Ok((seen.path, if seen.kind == Kind::Directory { Node::Folder } else { Node::File }))
}

/// `GetFileSecurity(名前, 部分, 記述子, 大きさ, 要る大きさ)` の引数。
type Query = (Va, Flags, Handle, Number, WordOut);

/// A 版か W 版の `GetFileSecurity`。
fn querying(state: &mut dyn Securing, chars: Encoding, (name, info, buffer, size, needed): Query) -> Result<Answer, Stop> {
    let (path, node) = asked(state, chars, name, info)?;
    if info.0 & !(OWNER | GROUP | DACL | LABEL) != 0 {
        return Err(refused(Advapi32Case::OtherSecurityPart));
    }
    let record = record(state, &path.folded(), node)?;
    let parts = Parts { owner: info.0 & OWNER != 0, group: info.0 & GROUP != 0, dacl: info.0 & DACL != 0 };
    let exhausted = || refused(Advapi32Case::HeapExhausted);
    let descriptor = record.descriptor(parts).ok_or_else(exhausted)?;
    let length = sake_num::len32(descriptor.bytes.len()).ok_or_else(exhausted)?;
    guest(state).write_words(needed.at(), &[length])?;
    if size.0 < length {
        return Err(fails(WinError::INSUFFICIENT_BUFFER));
    }
    guest(state).write(Va::new(buffer.0), &descriptor.bytes)?;
    Ok(Answer::new(1))
}

/// 記述子から読んだ、置く部分。
struct Given {
    owner: Option<Vec<u8>>,
    group: Option<Vec<u8>>,
    list: Option<GivenList>,
}

/// 置く DACL。
struct GivenList {
    /// 項目。`None` は NULL の DACL。
    aces: Option<Vec<Ace>>,
    protected: bool,
    inheriting: Inheriting,
}

/// 番地 `at` の記述子の、`info` の部分。
fn given(state: &mut dyn Securing, Flags(info): Flags, at: Va) -> Result<Given, Stop> {
    let word = state.width();
    let head = Described { guest: guest(state), word }.head(at)?;
    if head.revision != REVISION {
        return Err(fails(WinError::UNKNOWN_REVISION));
    }
    let base = At(at.get());
    let mut principal = |part: Principal, wanted: u32| -> Result<Option<Vec<u8>>, Stop> {
        if info & wanted == 0 {
            return Ok(None);
        }
        let sid = head.principal(base, part);
        if sid == 0 {
            return Err(fails(WinError::INVALID_SECURITY_DESCR));
        }
        read_valid(&mut guest(state), Psid(sid))?.map(Some).ok_or_else(|| refused(Advapi32Case::InvalidSecuritySid))
    };
    let owner = principal(Principal::Owner, OWNER)?;
    let group = principal(Principal::Group, GROUP)?;
    let list = if info & DACL == 0 {
        None
    } else {
        let aces = match head.list(base, List::Dacl) {
            None | Some(0) => None,
            Some(list) => {
                let Some(acl) = valid_acl(&mut guest(state), Va::new(list))? else { return Err(fails(INVALID_ACL)) };
                let mut aces = listed(&acl).ok_or_else(|| refused(Advapi32Case::AceWithData))?;
                for ace in &mut aces {
                    ace.mask = FILES.map(ace.mask);
                }
                Some(aces)
            }
        };
        let inheriting = if head.control & AUTOMATIC == AUTOMATIC { Inheriting::Automatic } else { Inheriting::Manual };
        Some(GivenList { aces, protected: head.control & PROTECTED_LIST != 0, inheriting })
    };
    Ok(Given { owner, group, list })
}

/// 利用者が `record` の対象に `right` を持つことを確かめる。持たないときの答えは測っていない。
fn entitled(state: &dyn Securing, record: &Record, right: u32) -> Result<(), Stop> {
    if record.grants(Desired(right), state.elevated()) == Some(true) { Ok(()) } else { Err(refused(Advapi32Case::UnmeasuredAccess)) }
}

/// ディレクトリ `dir` の下の全てのもの。親が子より先になる。
fn descendants(state: &mut dyn Securing, dir: &HostPath) -> Result<Vec<(sake_host::FoldedPath, Node)>, Stop> {
    let mut found = Vec::new();
    let mut waiting = vec![dir.clone()];
    while let Some(dir) = waiting.pop() {
        let listed = match state.list(&dir) {
            Ok(listed) => listed,
            Err(error @ (StorageError::NotFound | StorageError::PathNotFound | StorageError::NotDirectory | StorageError::AccessDenied | StorageError::IsDirectory | StorageError::AlreadyExists | StorageError::NotEmpty | StorageError::Failed)) => {
                return Err(Stop::Halt(Halt::Storage(error)));
            }
        };
        for entry in listed {
            let child = dir.child(entry.name);
            let node = match entry.kind {
                ListedKind::Directory => {
                    waiting.push(child.clone());
                    Node::Folder
                }
                ListedKind::File { .. } => Node::File,
            };
            found.push((child.folded(), node));
        }
    }
    Ok(found)
}

/// `SetFileSecurity(名前, 部分, 記述子)` の引数。
type Placing = (Va, Flags, Handle);

/// A 版か W 版の `SetFileSecurity`。
fn placing(state: &mut dyn Securing, chars: Encoding, (name, info, descriptor): Placing) -> Result<Answer, Stop> {
    let (path, node) = asked(state, chars, name, info)?;
    if info.0 & LABEL != 0 {
        return Err(refused(Advapi32Case::OtherSecurityPart));
    }
    let Given { owner, group, list } = given(state, info, Va::new(descriptor.0))?;
    let folded = path.folded();
    let mut next = record(state, &folded, node)?;
    if owner.is_some() || group.is_some() {
        entitled(state, &next, WRITE_OWNER)?;
    }
    if list.is_some() {
        entitled(state, &next, WRITE_DAC)?;
    }
    if let Some(owner) = owner {
        let user = Account::by_name(USER_NAME).map(Account::sid);
        if !state.elevated() && user.as_ref() != Some(&owner) {
            return Err(fails(INVALID_OWNER));
        }
        next.owner = owner;
    }
    if let Some(group) = group {
        next.group = group;
    }
    // 下のものは DACL と継承の印だけを受け継ぐので、DACL を置くときだけ今の記述子を持たせる。
    let mut existing = Vec::new();
    if let Some(GivenList { aces, protected, inheriting }) = list {
        next.dacl = aces;
        next.protected = protected;
        next.inheriting = inheriting;
        if node == Node::Folder {
            existing = descendants(state, &path)?;
        }
    }
    if state.files().place_security(&folded, next, &existing) { Ok(Answer::new(1)) } else { Err(refused(Advapi32Case::UnmeasuredInheritance)) }
}

/// `GetFileSecurityA(名前, 部分, 記述子, 大きさ, 要る大きさ)`。
///
/// # 契約
/// - 拒む: 触れない番地は `Fault`、所有者・組・DACL・ラベルの他の部分と、受け継ぐ中身を測っていないものは `Refused`
/// - 後: NULL と空の名前は ERROR_INVALID_NAME、無い名前はその誤り、部分が無ければ ERROR_ACCESS_DENIED、SACL は
///   ERROR_PRIVILEGE_NOT_HELD。他は要る大きさを書き、足りなければ ERROR_INSUFFICIENT_BUFFER、足りれば頼んだ部分の自己相対の
///   記述子を書いて TRUE @test(what_is_placed_is_queried) @test(sake::guests getsec::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn get_file_security_a<S: Securing>(mut state: S, args: Query) -> Result<Answer, Halt> {
    finish(querying(&mut state, Encoding::Ansi, args))
}

/// `GetFileSecurityW`。
///
/// # 契約
/// - 後: 名前が UTF-16 の [`get_file_security_a`] @test(what_is_placed_is_queried) @test(sake::guests getsec::the_default_host_matches_windows)
///
/// # Errors
///
/// [`get_file_security_a`] と同じ。
pub fn get_file_security_w<S: Securing>(mut state: S, args: Query) -> Result<Answer, Halt> {
    finish(querying(&mut state, Encoding::Wide, args))
}

/// `SetFileSecurityA(名前, 部分, 記述子)`。
///
/// # 契約
/// - 拒む: 触れない番地は `Fault`、ラベル、許すと拒むの他の項目、権利の判定か受け継ぐ中身を測っていないものは `Refused`
/// - 後: 名前と部分は [`get_file_security_a`] の順に確かめる。版が 1 でなければ ERROR_UNKNOWN_REVISION、置く所有者か組が無ければ
///   ERROR_INVALID_SECURITY_DESCR、正しくない DACL は ERROR_INVALID_ACL。昇格していなければ所有者は利用者だけで、他は
///   ERROR_INVALID_OWNER。成れば総称の権利を写した DACL をそのまま置き、下の在るものは変えずに TRUE
///   @test(what_is_placed_is_queried) @test(sake::guests getsec::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn set_file_security_a<S: Securing>(mut state: S, args: Placing) -> Result<Answer, Halt> {
    finish(placing(&mut state, Encoding::Ansi, args))
}

/// `SetFileSecurityW`。
///
/// # 契約
/// - 後: 名前が UTF-16 の [`set_file_security_a`] @test(what_is_placed_is_queried) @test(sake::guests getsec::the_default_host_matches_windows)
///
/// # Errors
///
/// [`set_file_security_a`] と同じ。
pub fn set_file_security_w<S: Securing>(mut state: S, args: Placing) -> Result<Answer, Halt> {
    finish(placing(&mut state, Encoding::Wide, args))
}
