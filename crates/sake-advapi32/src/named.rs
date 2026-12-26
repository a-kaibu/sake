//! 名前で引くセキュリティの advapi32 の `GetNamedSecurityInfo`・`SetNamedSecurityInfo` (A と W)。
//!
//! 記述子はファイルの表が持ち、継承は [`sake_advapi32_core::inherit`] で作る。答えは戻り値の Win32 の番号である。断る順、出力と
//! 最後のエラーへの触れ方は Windows の実機の答え (guest/namedsec.golden)。対象はファイルとフォルダーだけを扱う。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{Flags, Number};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::kernel32::folders::Chars as Names;
use sake::win::kernel32::secured::{Object, object};
use sake_advapi32_core::access::Desired;
use sake_advapi32_core::account::{Account, USER_NAME};
use sake_advapi32_core::inherit::{Ace, Node, Parts, Protection, Record, listed};

use crate::Advapi32;
use crate::acl::valid_acl;
use crate::cases::Advapi32Case;
use crate::sid::memory::read_valid;

/// 名前で引く関数。
pub static APIS: [Api; 4] = [
    api!(Advapi32, "GetNamedSecurityInfoA", get_named_a),
    api!(Advapi32, "GetNamedSecurityInfoW", get_named_w),
    api!(Advapi32, "SetNamedSecurityInfoA", set_named_a),
    api!(Advapi32, "SetNamedSecurityInfoW", set_named_w),
];

/// SE_FILE_OBJECT。
const FILE_OBJECT: u32 = 1;
/// SE_OBJECT_TYPE の知っている最後 (SE_REGISTRY_WOW64_64KEY)。
const LAST_OBJECT: u32 = 13;

pub(crate) const OWNER: u32 = 0x1;
pub(crate) const GROUP: u32 = 0x2;
pub(crate) const DACL: u32 = 0x4;
pub(crate) const SACL: u32 = 0x8;
pub(crate) const LABEL: u32 = 0x10;
pub(crate) const PROTECTED: u32 = 0x8000_0000;
pub(crate) const UNPROTECTED: u32 = 0x2000_0000;

/// WRITE_DAC。
const WRITE_DAC: u32 = 0x4_0000;
/// WRITE_OWNER。
const WRITE_OWNER: u32 = 0x8_0000;

const BAD_NAME: WinError = WinError::INVALID_NAME;
const INVALID_OWNER: WinError = WinError::code::<1307>();
const INVALID_ACL: WinError = WinError::code::<1336>();
const NO_TOKEN: WinError = WinError::code::<1008>();

/// `GetNamedSecurityInfo(名前, 種類, 部分, 所有者, 組, DACL, SACL, 記述子)` の引数。
type Get = (Va, Number, Flags, Va, Va, Va, Va, Va);
/// `SetNamedSecurityInfo(名前, 種類, 部分, 所有者, 組, DACL, SACL)` の引数。
type Set = (Va, Number, Flags, Va, Va, Va, Va);

/// 番号 `error` を戻り値にした返し。
pub(crate) const fn answered(error: WinError) -> Reply {
    Reply::Return(error.number())
}

/// 名前 `name` のファイルかフォルダー。名前の誤りと無い名前は戻り値にする。
fn found(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Names, name: Va) -> Result<Result<(sake::host::FoldedPath, Node), Reply>, End> {
    // 空の名前は ERROR_INVALID_NAME。
    let width = match chars {
        Names::Ansi => 1,
        Names::Wide => 2,
    };
    match ctx.read_vec_or_raise(name, width)? {
        Ok(first) if first.iter().all(|byte| *byte == 0) => return Ok(Err(answered(BAD_NAME))),
        Ok(_) => {}
        Err(reply) => return Ok(Err(reply)),
    }
    Ok(match object(&mut ctx.base(), api, name.get(), chars)? {
        Object::There { path, node } => Ok((path, node)),
        Object::Fail(error) => Err(answered(error)),
        Object::Raise(reply) => Err(reply),
    })
}

/// `path` の記述子。
fn record(ctx: &Ctx<'_, '_, Advapi32>, api: &'static str, path: &sake::host::FoldedPath, node: Node) -> Result<Record, End> {
    ctx.core().files.security(path, node).ok_or_else(|| unsupported(api, Advapi32Case::UnmeasuredInheritance))
}

/// # 契約
/// - 拒む: ファイルの他の種類の対象と、受け継ぐ中身を測っていないものは `Unsupported`
/// - 後: NULL の名前は ERROR_INVALID_PARAMETER (何にも触れない)。他は引く部分の受け取り先と記述子の受け取り先を NULL にし、知らない
///   種類、昇格していないときの SACL (ERROR_PRIVILEGE_NOT_HELD)、名前の誤りを戻り値にする。成れば頼んだ部分だけの自己相対の記述子を
///   ヒープに置き、受け取り先に記述子と中の番地を書いて 0 を返し、最後のエラーは ERROR_INVALID_PARAMETER
///   @test(sake::guests namedsec::the_default_host_matches_windows)
/// - 変える: ctx
fn get_named(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Names, (name, kind, info, owner, group, dacl, sacl, out): Get) -> Result<Reply, End> {
    let info = info.0;
    let asked = Outputs { info, places: [owner, group, dacl, sacl], descriptor: out };
    if name.get() == 0 {
        return Ok(answered(WinError::INVALID_PARAMETER));
    }
    if let Err(reply) = asked.blank(ctx)? {
        return Ok(reply);
    }
    if let Err(reply) = of_file(api, kind.0, info, OWNER | GROUP | DACL | SACL | LABEL)? {
        return Ok(reply);
    }
    if info & SACL != 0 && !ctx.core().start.elevated {
        return Ok(answered(WinError::PRIVILEGE_NOT_HELD));
    }
    let (path, node) = match found(ctx, api, chars, name)? {
        Ok(found) => found,
        Err(reply) => return Ok(reply),
    };
    let record = record(ctx, api, &path, node)?;
    deliver(ctx, api, &record, info, [owner, group, dacl], out)
}

/// 対象の種類 `kind` と部分 `info` の呼び出しを扱えるか。扱うのはファイルの `parts` の部分。
///
/// # 契約
/// - 拒む: ファイルの他の種類の対象と `parts` の外の部分は `Unsupported`
/// - 後: 知らない種類は ERROR_INVALID_PARAMETER を返し値にする @test(sake::guests handlesec::the_default_host_matches_windows)
pub(crate) fn of_file(api: &'static str, kind: u32, info: u32, parts: u32) -> Result<Result<(), Reply>, End> {
    if kind == 0 || kind > LAST_OBJECT {
        return Ok(Err(answered(WinError::INVALID_PARAMETER)));
    }
    if kind != FILE_OBJECT {
        return Err(unsupported(api, Advapi32Case::OtherSecuredObject));
    }
    if info & !parts != 0 {
        return Err(unsupported(api, Advapi32Case::OtherSecurityPart));
    }
    Ok(Ok(()))
}

/// 引く呼び出しの受け取り先。
pub(crate) struct Outputs {
    /// 引く部分。
    pub(crate) info: u32,
    /// 所有者、組、DACL、SACL の番地の受け取り先。
    pub(crate) places: [Va; 4],
    /// 記述子の番地の受け取り先。
    pub(crate) descriptor: Va,
}

impl Outputs {
    /// 引く部分の受け取り先。
    fn asked(&self) -> impl Iterator<Item = Va> + '_ {
        [OWNER, GROUP, DACL, SACL | LABEL].into_iter().zip(self.places).filter_map(|(part, place)| (self.info & part != 0 && place.get() != 0).then_some(place))
    }

    /// 引く部分の受け取り先と記述子の受け取り先を NULL にする。書く所がどこにも無ければ ERROR_INVALID_PARAMETER を返し値にする。
    pub(crate) fn blank(&self, ctx: &mut Ctx<'_, '_, Advapi32>) -> Result<Result<(), Reply>, End> {
        if self.descriptor.get() == 0 && self.asked().next().is_none() {
            return Ok(Err(answered(WinError::INVALID_PARAMETER)));
        }
        for place in self.asked().chain((self.descriptor.get() != 0).then_some(self.descriptor)) {
            if let Err(reply) = ctx.write_or_raise(place, &[0; 4])? {
                return Ok(Err(reply));
            }
        }
        Ok(Ok(()))
    }
}

/// `record` の `info` の部分だけの自己相対の記述子をヒープに置き、受け取り先 (所有者、組、DACL と記述子) に番地を書く。
///
/// # 契約
/// - 後: 成れば 0 を返し、最後のエラーは ERROR_INVALID_PARAMETER @test(sake::guests namedsec::the_default_host_matches_windows) @test(sake::guests handlesec::the_default_host_matches_windows)
/// - 変える: ctx
pub(crate) fn deliver(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, record: &Record, info: u32, [owner, group, dacl]: [Va; 3], out: Va) -> Result<Reply, End> {
    let parts = Parts { owner: info & OWNER != 0, group: info & GROUP != 0, dacl: info & DACL != 0 };
    let descriptor = record.descriptor(parts).ok_or_else(|| unsupported(api, Advapi32Case::HeapExhausted))?;
    let size = sake_num::len32(descriptor.bytes.len()).ok_or_else(|| unsupported(api, Advapi32Case::HeapExhausted))?;
    let block = ctx.heap_alloc(size)?.ok_or_else(|| unsupported(api, Advapi32Case::HeapExhausted))?;
    if let Err(reply) = ctx.write_or_raise(Va::new(block), &descriptor.bytes)? {
        return Ok(reply);
    }
    let inside = [(owner, descriptor.owner), (group, descriptor.group), (dacl, descriptor.dacl)];
    for (place, offset) in inside.into_iter().filter(|(place, offset)| place.get() != 0 && *offset != 0) {
        if let Err(reply) = ctx.write_or_raise(place, &sake_advapi32_core::acl::Base(block).at(offset).to_le_bytes())? {
            return Ok(reply);
        }
    }
    if out.get() != 0
        && let Err(reply) = ctx.write_or_raise(out, &block.to_le_bytes())?
    {
        return Ok(reply);
    }
    ctx.set_last_error(WinError::INVALID_PARAMETER)?;
    Ok(answered(WinError::SUCCESS))
}

/// 利用者が `record` の対象に `right` を持つことを確かめる。持たないときの答えは測っていない。
fn entitled(ctx: &Ctx<'_, '_, Advapi32>, api: &'static str, record: &Record, right: u32) -> Result<(), End> {
    let granted = record.grants(Desired(right), ctx.core().start.elevated);
    if granted == Some(true) { Ok(()) } else { Err(unsupported(api, Advapi32Case::UnmeasuredAccess)) }
}

/// 番地 `at` の SID。NULL は ERROR_INVALID_PARAMETER を返し、SID でないものは測っていない。
fn principal(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, at: Va) -> Result<Result<Vec<u8>, Reply>, End> {
    if at.get() == 0 {
        return Ok(Err(answered(WinError::INVALID_PARAMETER)));
    }
    read_valid(ctx, at)?.ok_or_else(|| unsupported(api, Advapi32Case::InvalidSecuritySid)).map(Ok)
}

/// 付ける DACL。`None` は NULL の DACL。
fn given(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, at: Va) -> Result<Result<Option<Vec<Ace>>, Reply>, End> {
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
/// - 変える: ctx
fn set_named(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Names, (name, kind, info, owner, group, dacl, sacl): Set) -> Result<Reply, End> {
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
    let change = match change(ctx, api, info, [owner, group, dacl])? {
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
/// - 変える: ctx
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

fn get_named_a(ctx: &mut Ctx<'_, '_, Advapi32>, args: Get) -> Result<Reply, End> {
    get_named(ctx, "GetNamedSecurityInfoA", Names::Ansi, args)
}

fn get_named_w(ctx: &mut Ctx<'_, '_, Advapi32>, args: Get) -> Result<Reply, End> {
    get_named(ctx, "GetNamedSecurityInfoW", Names::Wide, args)
}

fn set_named_a(ctx: &mut Ctx<'_, '_, Advapi32>, args: Set) -> Result<Reply, End> {
    set_named(ctx, "SetNamedSecurityInfoA", Names::Ansi, args)
}

fn set_named_w(ctx: &mut Ctx<'_, '_, Advapi32>, args: Set) -> Result<Reply, End> {
    set_named(ctx, "SetNamedSecurityInfoW", Names::Wide, args)
}
