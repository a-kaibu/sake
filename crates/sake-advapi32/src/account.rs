//! 名前と SID の引き合いと特権の名前 (advapi32 の `LookupAccountSidA`・`W`・`LookupAccountNameA`・`W`・
//! `LookupPrivilegeNameA`・`W`)。
//!
//! 知っている利用者と組は [`sake_advapi32_core::account`]。答えと入れ物の扱いは Windows 実機で測った (guest/accounts.golden、
//! guest/rawptrk.golden)。

use sake::end::End;
use sake::win::args::Psid;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_advapi32_core::account::{Account, MACHINE_NAME};
use sake_advapi32_core::privilege;
use sake_num::{Absent, OrAbsent as _};

use crate::Advapi32;
use crate::cases::Advapi32Case;
use sake_advapi32_core::sid::len as sid_len;
use sake_advapi32_core::sid::{Head, valid};

/// 名前と SID の引き合いの関数。
pub static APIS: [Api; 6] = [
    api!(Advapi32, "LookupAccountNameA", portable lookup_account_name_a),
    api!(Advapi32, "LookupAccountNameW", portable lookup_account_name_w),
    api!(Advapi32, "LookupAccountSidA", portable lookup_account_sid_a),
    api!(Advapi32, "LookupAccountSidW", portable lookup_account_sid_w),
    api!(Advapi32, "LookupPrivilegeNameA", portable lookup_privilege_name_a),
    api!(Advapi32, "LookupPrivilegeNameW", portable lookup_privilege_name_w),
];

/// ERROR_NONE_MAPPED
const NONE_MAPPED: WinError = WinError::code::<1332>();
/// ERROR_NO_SUCH_PRIVILEGE
const NO_SUCH_PRIVILEGE: WinError = WinError::code::<1313>();
/// RPC_X_NULL_REF_POINTER
const NULL_REFERENCE: WinError = WinError::code::<1780>();
/// 機械と利用者の名前の長さの上限 (これより長い名前はどれでもない)。
const LONGEST_NAME: usize = 1024;

/// 文字の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Chars {
    /// ANSI。
    Ansi,
    /// UTF-16。
    Wide,
}

impl Chars {
    /// ASCII の文字列 `text` と終わりの 0 のバイト。
    fn bytes(self, text: &str) -> Vec<u8> {
        let units = text.bytes().chain([0]);
        match self {
            Self::Ansi => units.collect(),
            Self::Wide => units.flat_map(|byte| u16::from(byte).to_le_bytes()).collect(),
        }
    }
}

/// 番地 `at` の文字列。[`LONGEST_NAME`] より長ければ `None`、読めなければ例外の返し。
pub(super) fn text(ctx: &mut Ctx<'_, '_, Advapi32>, chars: Chars, at: Va) -> Result<Result<Option<String>, Reply>, End> {
    let place = ctx.at();
    Ok(match chars {
        Chars::Ansi => abi::read_c_string(ctx.process(), ctx.env(), at, LONGEST_NAME)
            .or_raise(place)?
            .map(|bytes| bytes.map(|bytes| bytes.into_iter().map(char::from).collect())),
        Chars::Wide => abi::read_wide(ctx.process(), ctx.env(), at, LONGEST_NAME).or_raise(place)?
            // 対になっていないサロゲートのある名前はどれでもない。
            .map(|wide| wide.and_then(|wide| wide.units().iter().map(|&unit| char::from_u32(u32::from(unit))).collect())),
    })
}

/// 引く機械 `system` が、この機械でなければ `Unsupported`。NULL・空・機械の名前 (前の `\\` はあってもよい) はこの機械。
fn this_machine(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, system: Va) -> Result<Result<(), Reply>, End> {
    if system.get() == 0 {
        return Ok(Ok(()));
    }
    let name = match text(ctx, chars, system)? {
        Ok(Some(name)) => name,
        Ok(None) => return Err(unsupported(api, Advapi32Case::OtherSystem)),
        Err(reply) => return Ok(Err(reply)),
    };
    let bare = name.strip_prefix("\\\\").absent(Absent::Omitted, &name);
    if name.is_empty() {
        return Ok(Ok(()));
    }
    if !bare.eq_ignore_ascii_case(MACHINE_NAME) {
        return Err(unsupported(api, Advapi32Case::OtherSystem));
    }
    // 機械を名前で指すと、成功しても最後のエラーは ERROR_ENVVAR_NOT_FOUND に変わる。
    ctx.set_last_error(WinError::ENVVAR_NOT_FOUND)?;
    Ok(Ok(()))
}

/// 大きさを順に読む。
fn rooms(ctx: &mut Ctx<'_, '_, Advapi32>, [first, second]: [Va; 2]) -> Result<Result<[u32; 2], Reply>, End> {
    Ok(match ctx.read_or_raise::<u32>(first)? {
        Ok(first) => ctx.read_or_raise::<u32>(second)?.map(|second| [first, second]),
        Err(reply) => Err(reply),
    })
}

/// 番地と中身の組を順に書く。NULL の番地も書こうとする。
fn put(ctx: &mut Ctx<'_, '_, Advapi32>, writes: &[(Va, &[u8])]) -> Result<Result<(), Reply>, End> {
    for &(at, bytes) in writes {
        if let Err(reply) = ctx.write_or_raise(at, bytes)? {
            return Ok(Err(reply));
        }
    }
    Ok(Ok(()))
}

/// 名前か SID の長さ。表の中身は短い。
fn length<T>(of: &[T]) -> Result<u32, End> {
    sake_num::len32(of.len()).ok_or(unsupported("LookupAccountSidA", Advapi32Case::SizelessOut))
}

/// `LookupAccountSid(機械, SID, 名前, 名前の大きさ, 領域, 領域の大きさ, 種類)` の引数。
type SidArgs = (Va, Psid, Va, Va, Va, Va, Va);

/// # 契約
/// - 拒む: 別の機械は `Unsupported`
/// - 後: 壊れた SID は ERROR_INVALID_PARAMETER、知らない SID は ERROR_NONE_MAPPED で大きさに触れない。名前か領域が入れ物に収まらなければ、両方の大きさに 0 を含めた長さを書いて ERROR_INSUFFICIENT_BUFFER。収まれば番地が NULL でない文字列を書き、長さと種類を書いて TRUE (最後のエラーは変えない) @test(sake::guests accounts::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 一部を書いた後で書けない
fn lookup_account_sid(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, (system, sid, name, name_size, domain, domain_size, kind): SidArgs) -> Result<Reply, End> {
    let sid = Va::new(sid.0);
    if let Err(reply) = this_machine(ctx, api, chars, system)? {
        return Ok(reply);
    }
    if sid.get() == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    // 部分の数を版より先に読む。
    let count = match ctx.read_or_raise::<u8>(Va::new(sid.get().wrapping_add(1)))? {
        Ok(count) => count,
        Err(reply) => return Ok(reply),
    };
    let revision = match ctx.read_or_raise::<u8>(sid)? {
        Ok(revision) => revision,
        Err(reply) => return Ok(reply),
    };
    if !valid(Head { revision, count }) {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let bytes = match ctx.read_vec_or_raise(sid, sid_len(count))? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    let Some(account) = Account::by_sid(&bytes) else {
        return ctx.fail(NONE_MAPPED, FALSE);
    };
    let [name_room, domain_room] = match rooms(ctx, [name_size, domain_size])? {
        Ok(rooms) => rooms,
        Err(reply) => return Ok(reply),
    };
    let lengths = [length(account.name.as_bytes())?, length(account.domain.as_bytes())?];
    let [name_length, domain_length] = lengths;
    if name_room <= name_length || domain_room <= domain_length {
        let needed = lengths.map(|length| length.saturating_add(1).to_le_bytes());
        let [name_needed, domain_needed] = &needed;
        return match put(ctx, &[(name_size, name_needed), (domain_size, domain_needed)])? {
            Ok(()) => ctx.fail(WinError::INSUFFICIENT_BUFFER, FALSE),
            Err(reply) => Ok(reply),
        };
    }
    if let Err(reply) = ctx.write_or_raise(kind, &account.kind.code().to_le_bytes())? {
        return Ok(reply);
    }
    for (at, text) in [(name, account.name), (domain, account.domain)] {
        if at.get() != 0
            && let Err(reply) = ctx.write_or_raise(at, &chars.bytes(text))?
        {
            return Ok(reply);
        }
    }
    let told = put(ctx, &[(name_size, &name_length.to_le_bytes()), (domain_size, &domain_length.to_le_bytes())])?;
    Ok(match told {
        Ok(()) => Reply::Return(TRUE),
        Err(reply) => reply,
    })
}

fn lookup_account_sid_a(ctx: &mut Ctx<'_, '_, Advapi32>, args: SidArgs) -> Result<Reply, End> {
    lookup_account_sid(ctx, "LookupAccountSidA", Chars::Ansi, args)
}

fn lookup_account_sid_w(ctx: &mut Ctx<'_, '_, Advapi32>, args: SidArgs) -> Result<Reply, End> {
    lookup_account_sid(ctx, "LookupAccountSidW", Chars::Wide, args)
}

/// `LookupAccountName(機械, 名前, SID, SID の大きさ, 領域, 領域の大きさ, 種類)` の引数。
type NameArgs = (Va, Va, Psid, Va, Va, Va, Va);

/// # 契約
/// - 拒む: 別の機械は `Unsupported`
/// - 後: 知らない名前は ERROR_NONE_MAPPED で大きさに触れない。SID か領域が入れ物に収まらなければ、SID の大きさと 0 を含めた領域の長さを書いて ERROR_INSUFFICIENT_BUFFER。収まれば SID と領域と領域の長さと種類を書いて TRUE (SID の大きさと最後のエラーは変えない) @test(sake::guests accounts::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 一部を書いた後で書けない
fn lookup_account_name(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, (system, account_name, sid, sid_size, domain, domain_size, kind): NameArgs) -> Result<Reply, End> {
    let sid = Va::new(sid.0);
    if let Err(reply) = this_machine(ctx, api, chars, system)? {
        return Ok(reply);
    }
    // NULL の名前は空の名前と同じ。
    let wanted = if account_name.get() == 0 {
        Some(String::new())
    } else {
        match text(ctx, chars, account_name)? {
            Ok(wanted) => wanted,
            Err(reply) => return Ok(reply),
        }
    };
    let Some(account) = wanted.as_deref().and_then(Account::by_name) else {
        return ctx.fail(NONE_MAPPED, FALSE);
    };
    let [sid_room, domain_room] = match rooms(ctx, [sid_size, domain_size])? {
        Ok(rooms) => rooms,
        Err(reply) => return Ok(reply),
    };
    let bytes = account.sid();
    let needed = length(&bytes)?;
    let domain_length = length(account.domain.as_bytes())?;
    if sid_room < needed || domain_room <= domain_length {
        let told = put(ctx, &[(sid_size, &needed.to_le_bytes()), (domain_size, &domain_length.saturating_add(1).to_le_bytes())])?;
        return match told {
            Ok(()) => ctx.fail(WinError::INSUFFICIENT_BUFFER, FALSE),
            Err(reply) => Ok(reply),
        };
    }
    let told = put(ctx, &[(sid, &bytes), (domain, &chars.bytes(account.domain)), (domain_size, &domain_length.to_le_bytes()), (kind, &account.kind.code().to_le_bytes())])?;
    Ok(match told {
        Ok(()) => Reply::Return(TRUE),
        Err(reply) => reply,
    })
}

fn lookup_account_name_a(ctx: &mut Ctx<'_, '_, Advapi32>, args: NameArgs) -> Result<Reply, End> {
    lookup_account_name(ctx, "LookupAccountNameA", Chars::Ansi, args)
}

fn lookup_account_name_w(ctx: &mut Ctx<'_, '_, Advapi32>, args: NameArgs) -> Result<Reply, End> {
    lookup_account_name(ctx, "LookupAccountNameW", Chars::Wide, args)
}

/// # 契約
/// - 拒む: 別の機械は `Unsupported`
/// - 後: 特権の番号でなければ ERROR_NO_SUCH_PRIVILEGE で大きさに触れない。収まらなければ 0 を含めた長さを書いて ERROR_INSUFFICIENT_BUFFER。収まれば名前と長さを書いて TRUE で最後のエラーは 0 @test(sake::guests accounts::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 一部を書いた後で書けない
fn lookup_privilege_name(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, (system, luid, name, size): (Va, Va, Va, Va)) -> Result<Reply, End> {
    // W 版でも機械の名前は同じに扱う (UTF-16)。
    if let Err(reply) = this_machine(ctx, api, chars, system)? {
        return Ok(reply);
    }
    if luid.get() == 0 {
        return ctx.fail(NULL_REFERENCE, FALSE);
    }
    let [low, high] = match ctx.read_or_raise::<[u32; 2]>(luid)? {
        Ok(luid) => luid,
        Err(reply) => return Ok(reply),
    };
    let Some(found) = privilege::name(low).filter(|_| high == 0) else {
        return ctx.fail(NO_SUCH_PRIVILEGE, FALSE);
    };
    let room = match ctx.read_or_raise::<u32>(size)? {
        Ok(room) => room,
        Err(reply) => return Ok(reply),
    };
    let found_length = length(found.as_bytes())?;
    if room <= found_length {
        return match put(ctx, &[(size, &found_length.saturating_add(1).to_le_bytes())])? {
            Ok(()) => ctx.fail(WinError::INSUFFICIENT_BUFFER, FALSE),
            Err(reply) => Ok(reply),
        };
    }
    if let Err(reply) = put(ctx, &[(name, &chars.bytes(found)), (size, &found_length.to_le_bytes())])? {
        return Ok(reply);
    }
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(TRUE))
}

fn lookup_privilege_name_a(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Va, Va, Va, Va)) -> Result<Reply, End> {
    lookup_privilege_name(ctx, "LookupPrivilegeNameA", Chars::Ansi, args)
}

fn lookup_privilege_name_w(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Va, Va, Va, Va)) -> Result<Reply, End> {
    lookup_privilege_name(ctx, "LookupPrivilegeNameW", Chars::Wide, args)
}
