//! 名前で引くセキュリティの advapi32 の `GetNamedSecurityInfo`・`SetNamedSecurityInfo` (A と W)。
//!
//! 記述子はファイルの表が持ち、継承は [`sake_advapi32_core::inherit`] で作る。答えは戻り値の Win32 の番号である。断る順、出力と
//! 最後のエラーへの触れ方は Windows の実機の答え (guest/namedsec.golden)。対象はファイルとフォルダーだけを扱う。

mod set;

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{Flags, Number, Psid};
use sake::win::portable::WordOut;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_advapi32_core::access::Desired;
use sake_advapi32_core::inherit::{Node, Parts, Record};
use sake_kernel32::folders::Chars as Names;
use sake_kernel32::secured::{Object, object};

use crate::Advapi32;
use crate::cases::Advapi32Case;
use crate::sid::memory::read_valid;

pub(crate) use self::set::{apply, change};
use self::set::set_named;

/// 名前で引く関数。
pub static APIS: [Api; 4] = [
    api!(Advapi32, "GetNamedSecurityInfoA", portable get_named_a),
    api!(Advapi32, "GetNamedSecurityInfoW", portable get_named_w),
    api!(Advapi32, "SetNamedSecurityInfoA", portable set_named_a),
    api!(Advapi32, "SetNamedSecurityInfoW", portable set_named_w),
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
type Get = (Va, Number, Flags, WordOut, WordOut, WordOut, WordOut, WordOut);
/// `SetNamedSecurityInfo(名前, 種類, 部分, 所有者, 組, DACL, SACL)` の引数。
type Set = (Va, Number, Flags, Psid, Psid, Va, Va);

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
    pub(crate) places: [WordOut; 4],
    /// 記述子の番地の受け取り先。
    pub(crate) descriptor: WordOut,
}

impl Outputs {
    /// 引く部分の受け取り先。
    fn asked(&self) -> impl Iterator<Item = WordOut> + '_ {
        [OWNER, GROUP, DACL, SACL | LABEL].into_iter().zip(self.places).filter_map(|(part, place)| (self.info & part != 0 && place.at().get() != 0).then_some(place))
    }

    /// 引く部分の受け取り先と記述子の受け取り先を NULL にする。書く所がどこにも無ければ ERROR_INVALID_PARAMETER を返し値にする。
    pub(crate) fn blank(&self, ctx: &mut Ctx<'_, '_, Advapi32>) -> Result<Result<(), Reply>, End> {
        if self.descriptor.at().get() == 0 && self.asked().next().is_none() {
            return Ok(Err(answered(WinError::INVALID_PARAMETER)));
        }
        for place in self.asked().chain((self.descriptor.at().get() != 0).then_some(self.descriptor)) {
            if let Err(reply) = ctx.write_or_raise(place.at(), &place.encoded(0))? {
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
pub(crate) fn deliver(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, record: &Record, info: u32, [owner, group, dacl]: [WordOut; 3], out: WordOut) -> Result<Reply, End> {
    let parts = Parts { owner: info & OWNER != 0, group: info & GROUP != 0, dacl: info & DACL != 0 };
    let descriptor = record.descriptor(parts).ok_or_else(|| unsupported(api, Advapi32Case::HeapExhausted))?;
    let size = sake_num::len32(descriptor.bytes.len()).ok_or_else(|| unsupported(api, Advapi32Case::HeapExhausted))?;
    let block = ctx.heap_alloc(size)?.ok_or_else(|| unsupported(api, Advapi32Case::HeapExhausted))?;
    if let Err(reply) = ctx.write_or_raise(Va::new(block), &descriptor.bytes)? {
        return Ok(reply);
    }
    let inside = [(owner, descriptor.owner), (group, descriptor.group), (dacl, descriptor.dacl)];
    for (place, offset) in inside.into_iter().filter(|(place, offset)| place.at().get() != 0 && *offset != 0) {
        if let Err(reply) = ctx.write_or_raise(place.at(), &place.encoded(sake_advapi32_core::acl::Base(block).at(offset)))? {
            return Ok(reply);
        }
    }
    if out.at().get() != 0
        && let Err(reply) = ctx.write_or_raise(out.at(), &out.encoded(block))?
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
