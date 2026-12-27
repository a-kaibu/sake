//! 名前で付けるセキュリティ (SetNamedSecurityInfo) と、記録の書き換え。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_advapi32_core::account::{Account, USER_NAME};
use sake_advapi32_core::inherit::{Ace, listed, Node, Protection, Record};
use sake_kernel32::folders::Chars as Names;

use crate::Advapi32;
use crate::acl::valid_acl;
use crate::cases::Advapi32Case;

use super::{answered, DACL, entitled, FILE_OBJECT, found, GROUP, INVALID_ACL, INVALID_OWNER, LABEL, LAST_OBJECT, NO_TOKEN, OWNER, principal, PROTECTED, record, SACL, Set, UNPROTECTED, WRITE_DAC, WRITE_OWNER};

/// 付ける DACL。`None` は NULL の DACL。
pub(super) fn given(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, at: Va) -> Result<Result<Option<Vec<Ace>>, Reply>, End> {
    if at.get() == 0 {
        return Ok(Ok(None));
    }
    let Some(acl) = valid_acl(ctx, api, at)? else {
        ctx.set_last_error(INVALID_ACL)?;
        return Ok(Err(answered(INVALID_ACL)));
    };
    let aces = listed(&acl).ok_or_else(|| unsupported(api, Advapi32Case::AceWithData))?;
    Ok(Ok(Some(aces)))
}

/// # 契約
/// - 拒む: ファイルの他の種類の対象、ラベル、昇格したときの SACL、判定や継承を測っていないものは `Unsupported`
/// - 後: NULL の名前は ERROR_INVALID_PARAMETER、付ける部分が無ければ ERROR_ACCESS_DENIED。NULL の所有者と組は
///   ERROR_INVALID_PARAMETER、正しくない DACL は ERROR_INVALID_ACL、昇格していないときの SACL は ERROR_PRIVILEGE_NOT_HELD。
///   昇格していなければ所有者は利用者だけで、他は ERROR_INVALID_OWNER。成れば記述子を置いて下に受け継がせ、0 を返し、最後のエラーは
///   DACL を付けたときだけ、なりすましていれば ERROR_INVALID_PARAMETER、他は ERROR_NO_TOKEN @test(sake::guests namedsec::the_default_host_matches_windows)
pub(super) fn set_named(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Names, (name, kind, info, owner, group, dacl, sacl): Set) -> Result<Reply, End> {
    let info = info.0;
    if name.get() == 0 || kind.0 == 0 || kind.0 > LAST_OBJECT {
        return Ok(answered(WinError::INVALID_PARAMETER));
    }
    if kind.0 != FILE_OBJECT {
        return Err(unsupported(api, Advapi32Case::OtherSecuredObject));
    }
    if info & !(OWNER | GROUP | DACL | SACL | LABEL | PROTECTED | UNPROTECTED) != 0 || info & LABEL != 0 {
        return Err(unsupported(api, Advapi32Case::OtherSecurityPart));
    }
    if info & (OWNER | GROUP | DACL | SACL) == 0 {
        return Ok(answered(WinError::ACCESS_DENIED));
    }
    let change = match change(ctx, api, info, [Va::new(owner.0), Va::new(group.0), dacl])? {
        Ok(change) => change,
        Err(reply) => return Ok(reply),
    };
    let elevated = ctx.core().start.elevated;
    if info & SACL != 0 {
        // 昇格したときは SACL を置けるが、置いた後の答えは測っていない。
        if elevated || sacl.get() != 0 {
            return Err(unsupported(api, Advapi32Case::OtherSecurityPart));
        }
        return Ok(answered(WinError::PRIVILEGE_NOT_HELD));
    }
    let (path, node) = match found(ctx, api, chars, name)? {
        Ok(found) => found,
        Err(reply) => return Ok(reply),
    };
    let next = record(ctx, api, &path, node)?;
    if change.owner.is_some() || change.group.is_some() {
        entitled(ctx, api, &next, WRITE_OWNER)?;
    }
    if change.list.is_some() {
        entitled(ctx, api, &next, WRITE_DAC)?;
    }
    apply(ctx, api, &path, next, change, info)
}

/// 付ける部分。
pub(crate) struct Change {
    /// 所有者の SID。
    pub(crate) owner: Option<Vec<u8>>,
    /// 組の SID。
    pub(crate) group: Option<Vec<u8>>,
    /// DACL。
    pub(crate) list: Option<Listed>,
}

/// 付ける DACL。中の `None` は NULL の DACL。
pub(crate) struct Listed(Option<Vec<Ace>>);

/// `info` の指す、付ける部分を読む。
///
/// # 契約
/// - 後: NULL の所有者と組は ERROR_INVALID_PARAMETER、正しくない DACL は ERROR_INVALID_ACL を返し値にする
pub(crate) fn change(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, info: u32, [owner, group, dacl]: [Va; 3]) -> Result<Result<Change, Reply>, End> {
    let owner = if info & OWNER == 0 {
        None
    } else {
        match principal(ctx, api, owner)? {
            Ok(sid) => Some(sid),
            Err(reply) => return Ok(Err(reply)),
        }
    };
    let group = if info & GROUP == 0 {
        None
    } else {
        match principal(ctx, api, group)? {
            Ok(sid) => Some(sid),
            Err(reply) => return Ok(Err(reply)),
        }
    };
    let list = if info & DACL == 0 {
        None
    } else {
        match given(ctx, api, dacl)? {
            Ok(list) => Some(Listed(list)),
            Err(reply) => return Ok(Err(reply)),
        }
    };
    Ok(Ok(Change { owner, group, list }))
}

/// `path` の記述子 `next` に `change` を付けて置く。相手に触れてよいかは呼び手が確かめる。
///
/// # 契約
/// - 後: 昇格していなければ所有者は利用者だけで、他は ERROR_INVALID_OWNER。成れば記述子を置いて下に受け継がせ、0 を返し、最後の
///   エラーは DACL を付けたときだけ、なりすましていれば ERROR_INVALID_PARAMETER、他は ERROR_NO_TOKEN
///   @test(sake::guests namedsec::the_default_host_matches_windows) @test(sake::guests handlesec::the_default_host_matches_windows)
pub(crate) fn apply(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, path: &sake::host::FoldedPath, mut next: Record, change: Change, info: u32) -> Result<Reply, End> {
    let elevated = ctx.core().start.elevated;
    if let Some(owner) = change.owner {
        if !elevated && Account::by_name(USER_NAME).is_none_or(|user| user.sid() != owner) {
            ctx.set_last_error(INVALID_OWNER)?;
            return Ok(answered(INVALID_OWNER));
        }
        next.owner = owner;
    }
    if let Some(group) = change.group {
        next.group = group;
    }
    let listing = change.list.is_some();
    if let Some(Listed(list)) = change.list {
        let protection = if info & PROTECTED != 0 {
            Protection::Protected
        } else if info & UNPROTECTED != 0 {
            Protection::Unprotected
        } else {
            Protection::Kept
        };
        let above = path.parent().ok_or_else(|| unsupported(api, Advapi32Case::UnmeasuredInheritance))?;
        let parent = record(ctx, api, &above, Node::Folder)?;
        next = next.with_dacl(list.as_deref(), protection, &parent).ok_or_else(|| unsupported(api, Advapi32Case::UnmeasuredInheritance))?;
    }
    if !ctx.parts().1.files.set_security(path, next) {
        return Err(unsupported(api, Advapi32Case::UnmeasuredInheritance));
    }
    // 最後のエラーは DACL を付けたときだけ変わる。
    if listing {
        let impersonating = ctx.core().impersonation(ctx.thread()).is_some();
        ctx.set_last_error(if impersonating { WinError::INVALID_PARAMETER } else { NO_TOKEN })?;
    }
    Ok(answered(WinError::SUCCESS))
}
