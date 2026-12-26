//! アクセスの判定 (advapi32 の `AccessCheck`・`MapGenericMask`・`AreAllAccessesGranted`・`AreAnyAccessesGranted`)。
//! 決まりは [`sake_advapi32_core::access`]、ここはゲストのメモリとハンドルの表だけを扱う (guest/accesscheck.golden)。
//!
//! AccessCheck の調べる順: 引数の番地 (998)、総称の権利 (1360)、トークン (6・5・1309・1346)、記述子 (1338・998・1305)、定義の無い
//! 権利 (拒む)、ACCESS_SYSTEM_SECURITY (1314)、特権の組の大きさ (122)、一覧の項目。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use sake::win::args::AccessMask;
use sake::win::ctx::Ctx;
use sake::win::error::{Side, WinError};
use sake::win::handles::{Handle, Object};
use sake_advapi32_core::access::{Asked, Desired, Guarded, Held, Mapping, decide};
use sake_advapi32_core::descriptor::{At, Head, List, Principal, REVISION};
use sake_advapi32_core::token::{Kind, Level};
use sake_cpu::exec::Access;

use crate::Advapi32;
use crate::acl::read_acl;
use crate::cases::Advapi32Case;
use crate::sid::memory::read_valid;

pub static APIS: [Api; 4] = [
    api!(Advapi32, "AccessCheck", access_check),
    api!(Advapi32, "AreAllAccessesGranted", are_all_accesses_granted),
    api!(Advapi32, "AreAnyAccessesGranted", are_any_accesses_granted),
    api!(Advapi32, "MapGenericMask", map_generic_mask),
];

const NAME: &str = "AccessCheck";
/// 特権を一つ持つ PRIVILEGE_SET の大きさ。特権を使わない判定でも、これより小さい組は受け取らない。
const PRIVILEGE_SET: u32 = 20;
/// PRIVILEGE_SET の数の後の旗の位置。
const CONTROL_AT: u32 = 4;
/// GENERIC_MAPPING の大きさ。
const MAPPING: usize = 16;
/// 疑似ハンドル -6 (GetCurrentThreadEffectiveToken)。これ以上は疑似ハンドルのトークン。
const EFFECTIVE_TOKEN: u32 = 0xFFFF_FFFA;

/// AccessCheck の受け取り先。
#[derive(Clone, Copy)]
struct Outputs {
    privileges: Va,
    size: Va,
    granted: Va,
    status: Va,
}

/// 番地の引数を触れる順に確かめ、特権の組の大きさと写像を読む。
///
/// # 契約
/// - 拒む: 触れられない番地は ERROR_NOACCESS の返事。kome の失敗は `End`
/// - 後: 大きさの足りる特権の組には数 0 を書き、大きさと写像を返す @test(sake::guests accesscheck::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
fn outputs(ctx: &mut Ctx<'_, '_, Advapi32>, out: Outputs, mapping: Va) -> Result<Result<(u32, Mapping), Reply>, End> {
    let size = match abi::read_value::<u32>(ctx.process(), ctx.env(), out.size).or_fault()? {
        Ok(size) => size,
        Err(fault) => return ctx.fail(WinError::of_buffer(fault, Side::Out), FALSE).map(Err),
    };
    // 成否の受け取り先が書けないと Windows は利用者の番地で例外を起こす。その前に何を書くかは測っていない。
    let process = ctx.process();
    sake::win::env::abi::probe(process, ctx.env(), out.status, 4, Access::Write).or_fault()?.map_err(|_| unsupported(NAME, Advapi32Case::UnwritableAccessStatus))?;
    let places = [(out.privileges, if size >= PRIVILEGE_SET { 8 } else { 0 }), (out.size, 4), (out.granted, 4)];
    for (at, len) in places {
        let process = ctx.process();
        if let Err(fault) = sake::win::env::abi::probe(process, ctx.env(), at, len, Access::Write).or_fault()? {
            return ctx.fail(WinError::of_buffer(fault, Side::Out), FALSE).map(Err);
        }
    }
    let mut bytes = [0u8; MAPPING];
    if let Err(fault) = abi::read_into(ctx.process(), ctx.env(), mapping, &mut bytes).or_fault()? {
        return ctx.fail(WinError::of_buffer(fault, Side::Out), FALSE).map(Err);
    }
    let [r0, r1, r2, r3, w0, w1, w2, w3, x0, x1, x2, x3, a0, a1, a2, a3] = bytes;
    let mapping = Mapping {
        read: u32::from_le_bytes([r0, r1, r2, r3]),
        write: u32::from_le_bytes([w0, w1, w2, w3]),
        execute: u32::from_le_bytes([x0, x1, x2, x3]),
        all: u32::from_le_bytes([a0, a1, a2, a3]),
    };
    if size >= PRIVILEGE_SET {
        abi::write_u32(ctx.process(), ctx.env(), out.privileges, 0).or_unsupported(NAME, Advapi32Case::UnwritableReceiver)?;
    }
    Ok(Ok((size, mapping)))
}

/// 種類 `kind` のトークンを判定に使えない訳。
///
/// # 契約
/// - 後: プロセスのトークンは ERROR_NO_IMPERSONATION_TOKEN、匿名の水準は ERROR_BAD_IMPERSONATION_LEVEL、識別の水準以上は `None`
///   @test(sake::guests accesscheck::the_default_host_matches_windows)
///
/// 篩型で絞らない: 種類はどれでも
const fn refused(kind: Kind) -> Option<WinError> {
    match kind {
        Kind::Primary => Some(WinError::NO_IMPERSONATION_TOKEN),
        Kind::Impersonation(Level::Anonymous) => Some(WinError::BAD_IMPERSONATION_LEVEL),
        Kind::Impersonation(Level::Identification | Level::Impersonation | Level::Delegation) => None,
    }
}

/// 判定に使うトークンか。
///
/// # 契約
/// - 拒む: トークンでないハンドルは ERROR_INVALID_HANDLE、TOKEN_QUERY の無いハンドルは ERROR_ACCESS_DENIED、プロセスの
///   トークンは ERROR_NO_IMPERSONATION_TOKEN、匿名の水準は ERROR_BAD_IMPERSONATION_LEVEL の返事。疑似ハンドルは `Unsupported`
/// - 後: 識別の水準以上のなりすましのトークンなら受け付ける @test(sake::guests accesscheck::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
fn usable(ctx: &mut Ctx<'_, '_, Advapi32>, token: Handle) -> Result<Result<(), Reply>, End> {
    if token.0 >= EFFECTIVE_TOKEN {
        return Err(unsupported(NAME, Advapi32Case::PseudoTokenAccess));
    }
    let error = match ctx.core().handles.get(token) {
        Some(Object::Token(rights, kind)) if rights.query() => match refused(kind) {
            None => return Ok(Ok(())),
            Some(error) => error,
        },
        Some(Object::Token(..)) => WinError::ACCESS_DENIED,
        Some(_) | None => WinError::INVALID_HANDLE,
    };
    ctx.fail(error, FALSE).map(Err)
}

/// 記述子の所有者の SID と許可の一覧。
struct Read {
    owner: Vec<u8>,
    dacl: Option<Vec<u8>>,
}

/// 番地 `at` の記述子を読む。
///
/// # 契約
/// - 拒む: NULL と、所有者か組の無い記述子は ERROR_INVALID_SECURITY_DESCR、触れられない記述子は ERROR_NOACCESS、版の違いは
///   ERROR_UNKNOWN_REVISION の返事。読めない所有者や一覧は `Unsupported`
/// - 後: 所有者の SID と、あれば許可の一覧 (NULL の一覧は無いのと同じ) @test(sake::guests accesscheck::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (読めなければ断る)
fn described(ctx: &mut Ctx<'_, '_, Advapi32>, at: Va) -> Result<Result<Read, Reply>, End> {
    if at.get() == 0 {
        return ctx.fail(WinError::INVALID_SECURITY_DESCR, FALSE).map(Err);
    }
    let head = match abi::read_value::<[u8; 20]>(ctx.process(), ctx.env(), at).or_fault()? {
        Ok(bytes) => Head::read(bytes),
        Err(fault) => return ctx.fail(WinError::of_buffer(fault, Side::Out), FALSE).map(Err),
    };
    if head.revision != REVISION {
        return ctx.fail(WinError::UNKNOWN_REVISION, FALSE).map(Err);
    }
    let base = At(at.get());
    let owner = head.principal(base, Principal::Owner);
    if owner == 0 || head.principal(base, Principal::Group) == 0 {
        return ctx.fail(WinError::INVALID_SECURITY_DESCR, FALSE).map(Err);
    }
    let owner = read_valid(ctx, Va::new(owner))?.ok_or(unsupported(NAME, Advapi32Case::UnmeasuredAccess))?;
    let dacl = match head.list(base, List::Dacl) {
        None | Some(0) => None,
        Some(list) => Some(read_acl(ctx, Va::new(list))?.ok_or(unsupported(NAME, Advapi32Case::UnmeasuredAccess))?),
    };
    Ok(Ok(Read { owner, dacl }))
}

/// 判定の答えを書く。`control` は特権の組の旗を書くか。
///
/// # 契約
/// - 拒む: 確かめた受け取り先に書けなければ `Unsupported`
/// - 後: 与えた権利と成否を書き、拒めば最後のエラーを `refused` にして TRUE @test(sake::guests accesscheck::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: どの値でも (書くだけ)
fn told(ctx: &mut Ctx<'_, '_, Advapi32>, out: Outputs, (granted, status): (u32, bool), refused: WinError) -> Result<Reply, End> {
    for (at, value) in [(out.granted, granted), (out.status, u32::from(status))] {
        abi::write_u32(ctx.process(), ctx.env(), at, value).or_unsupported(NAME, Advapi32Case::UnwritableReceiver)?;
    }
    if !status {
        ctx.set_last_error(refused)?;
    }
    Ok(Reply::Return(TRUE))
}

/// `AccessCheck(記述子, トークン, 求める権利, 写像, 特権の組, 大きさ, 与えた権利の出力先, 成否の出力先)`。
///
/// # 契約
/// - 拒む: 引数とトークンと記述子はモジュールの説明の順に返事。測っていない組み合わせは `Unsupported`
/// - 後: [`decide`] の答えを書き、拒めば最後のエラーを ERROR_ACCESS_DENIED にする。与えれば最後のエラーを変えない
///   (guest/accesscheck.golden) @test(sake::guests accesscheck::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
fn access_check(
    ctx: &mut Ctx<'_, '_, Advapi32>,
    (descriptor, token, desired, mapping, privileges, size, granted, status): (Va, Handle, AccessMask, Va, Va, Va, Va, Va),
) -> Result<Reply, End> {
    let out = Outputs { privileges, size, granted, status };
    let (size, mapping) = match outputs(ctx, out, mapping)? {
        Ok(read) => read,
        Err(reply) => return Ok(reply),
    };
    let desired = Desired(desired.0);
    let asked = desired.asked();
    if asked == Asked::Generic {
        return ctx.fail(WinError::GENERIC_NOT_MAPPED, FALSE);
    }
    if let Err(reply) = usable(ctx, token)? {
        return Ok(reply);
    }
    let read = match described(ctx, descriptor)? {
        Ok(read) => read,
        Err(reply) => return Ok(reply),
    };
    let elevated = ctx.core().start.elevated;
    match asked {
        Asked::Undefined if size < PRIVILEGE_SET => return Err(unsupported(NAME, Advapi32Case::ShortUndefinedAccess)),
        Asked::Undefined => return told(ctx, out, (0, false), WinError::ACCESS_DENIED),
        Asked::SystemSecurity if elevated => return Err(unsupported(NAME, Advapi32Case::ElevatedSystemSecurity)),
        Asked::SystemSecurity => return told(ctx, out, (0, false), WinError::PRIVILEGE_NOT_HELD),
        Asked::Generic | Asked::Listed => {}
    }
    if size < PRIVILEGE_SET {
        abi::write_u32(ctx.process(), ctx.env(), out.size, PRIVILEGE_SET).or_unsupported(NAME, Advapi32Case::UnwritableReceiver)?;
        return ctx.fail(WinError::INSUFFICIENT_BUFFER, FALSE);
    }
    let guarded = Guarded { owner: &read.owner, dacl: read.dacl.as_deref() };
    let decision = decide(guarded, desired, mapping, elevated).map_err(|_| unsupported(NAME, Advapi32Case::UnmeasuredAccess))?;
    abi::write_u32(ctx.process(), ctx.env(), out.privileges.wrapping_add(CONTROL_AT), 0).or_unsupported(NAME, Advapi32Case::UnwritableReceiver)?;
    told(ctx, out, (decision.granted, decision.status), WinError::ACCESS_DENIED)
}

/// `MapGenericMask(旗の番地, 写像の番地)`。
///
/// # 契約
/// - 拒む: 触れられない番地は access violation の返事
/// - 後: 旗の総称の権利を [`Mapping::map`] で読み替えて書き戻し、最後のエラーを変えない。総称の権利が無ければ写像を読まない
///   (guest/accesscheck.golden の map、guest/rawptrk.golden の MapGenericMask) @test(sake::guests accesscheck::the_default_host_matches_windows) @test(sake::guests rawptrk::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
fn map_generic_mask(ctx: &mut Ctx<'_, '_, Advapi32>, (mask_at, mapping_at): (Va, Va)) -> Result<Reply, End> {
    let mask = match ctx.read_or_raise::<[u8; 4]>(mask_at)? {
        Ok(bytes) => u32::from_le_bytes(bytes),
        Err(reply) => return Ok(reply),
    };
    let identity = Mapping { read: 0, write: 0, execute: 0, all: 0 };
    let mapping = if identity.map(mask) == mask {
        identity
    } else {
        let [r0, r1, r2, r3, w0, w1, w2, w3, x0, x1, x2, x3, a0, a1, a2, a3] = match ctx.read_or_raise::<[u8; MAPPING]>(mapping_at)? {
            Ok(bytes) => bytes,
            Err(reply) => return Ok(reply),
        };
        Mapping {
            read: u32::from_le_bytes([r0, r1, r2, r3]),
            write: u32::from_le_bytes([w0, w1, w2, w3]),
            execute: u32::from_le_bytes([x0, x1, x2, x3]),
            all: u32::from_le_bytes([a0, a1, a2, a3]),
        }
    };
    if let Err(reply) = ctx.write_or_raise(mask_at, &mapping.map(mask).to_le_bytes())? {
        return Ok(reply);
    }
    Ok(Reply::Return(0))
}

/// `AreAllAccessesGranted(持つ権利, 問う権利)`。
///
/// # 契約
/// - 後: [`Held::all`] を返し、最後のエラーを変えない @test(sake::guests accesscheck::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも
const fn are_all_accesses_granted(_ctx: &mut Ctx<'_, '_, Advapi32>, (granted, desired): (AccessMask, AccessMask)) -> Result<Reply, End> {
    Ok(Reply::Return(if Held(granted.0).all(Desired(desired.0)) { TRUE } else { FALSE }))
}

/// `AreAnyAccessesGranted(持つ権利, 問う権利)`。
///
/// # 契約
/// - 後: [`Held::any`] を返し、最後のエラーを変えない @test(sake::guests accesscheck::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも
const fn are_any_accesses_granted(_ctx: &mut Ctx<'_, '_, Advapi32>, (granted, desired): (AccessMask, AccessMask)) -> Result<Reply, End> {
    Ok(Reply::Return(if Held(granted.0).any(Desired(desired.0)) { TRUE } else { FALSE }))
}
