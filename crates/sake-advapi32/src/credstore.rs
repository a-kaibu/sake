//! 資格情報の書き込み・読み出し・列挙・削除 (`CredWriteA/W`・`CredReadA/W`・`CredDeleteA/W`・`CredEnumerateA/W`・
//! `CredReadDomainCredentialsA/W`)。
//!
//! 置き場の規則は `sake_advapi32_core::store`。ここはゲストの構造体と文字列を読み、答えを書く。A 版は文字列を既定の
//! コードページで UTF-16 に直して置き、返すときに戻す。blob と属性の値はそのままのバイト。

mod guest;

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api, FALSE, TRUE, unsupported};
use sake::win::args::Number;
use sake::win::ctx::Ctx;
use sake::win::portable::{CredentialAt, TargetInformationAt, WordOut};
use sake::win::error::WinError;
use sake_advapi32_core::store::{Found, Named, Refusal};
use sake_advapi32_core::store::image::Credential;

use crate::Advapi32;
use crate::cases::Advapi32Case;

use self::guest::{block, Chars, code, draft, Fault, pointer, Read, rendered, string};

/// 関数の表。
pub static APIS: [Api; 10] = [
    api!(Advapi32, "CredDeleteA", portable cred_delete_a),
    api!(Advapi32, "CredDeleteW", portable cred_delete_w),
    api!(Advapi32, "CredEnumerateA", portable cred_enumerate_a),
    api!(Advapi32, "CredEnumerateW", portable cred_enumerate_w),
    api!(Advapi32, "CredReadA", portable cred_read_a),
    api!(Advapi32, "CredReadDomainCredentialsA", portable cred_read_domain_credentials_a),
    api!(Advapi32, "CredReadDomainCredentialsW", portable cred_read_domain_credentials_w),
    api!(Advapi32, "CredReadW", portable cred_read_w),
    api!(Advapi32, "CredWriteA", portable cred_write_a),
    api!(Advapi32, "CredWriteW", portable cred_write_w),
];

/// `CredWrite(構造体, 旗)`。
///
/// # 契約
/// - 拒む: [`draft`] と同じ
/// - 後: 置き場へ書いて最後のエラーを 0 にして TRUE。断れば置き場を変えず、その理由の FALSE @test(sake::guests credstore::the_default_host_matches_windows)
fn write(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, (credential, flags): (CredentialAt, Number)) -> Result<Reply, End> {
    let credential = credential.at();
    if credential.get() == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let draft = match draft(ctx, api, chars, credential)? {
        Ok(draft) => draft,
        Err(Fault) => return ctx.fail(WinError::INVALID_PARAMETER, FALSE),
    };
    let now = ctx.env().host.wall().utc;
    match ctx.dll_mut().credentials.write(draft, flags.0, now) {
        Ok(()) => ctx.fail(WinError::SUCCESS, TRUE),
        Err(refusal) => ctx.fail(code(refusal), FALSE),
    }
}

/// `CredRead(名前, 種類, 旗, 受け取り先)`。
///
/// # 契約
/// - 拒む: [`string`] と [`block`] と同じ
/// - 後: 新しいブロックの番地を書いて最後のエラーを 0 にして TRUE。断れば受け取り先に触れず FALSE。触れない引数と NULL の受け取り先は ERROR_INVALID_PARAMETER @test(sake::guests credstore::the_default_host_matches_windows) @test(sake::guests rawptr::the_default_host_matches_windows)
fn read(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, (target, kind, flags, out): (Va, Number, Number, WordOut)) -> Result<Reply, End> {
    let target = match string(ctx, api, chars, target)? {
        Ok(target) if out.at().get() != 0 => target,
        Ok(_) | Err(Fault) => return ctx.fail(WinError::INVALID_PARAMETER, FALSE),
    };
    let found = match ctx.dll().credentials.read(Named { target: target.as_deref(), kind: kind.0, flags: flags.0 }) {
        Ok(found) => rendered(ctx, api, chars, &found)?,
        Err(refusal) => return ctx.fail(code(refusal), FALSE),
    };
    let at = match block(ctx, api, &[found], false)? {
        Ok(at) => at,
        Err(reply) => return Ok(reply),
    };
    match abi::write_bytes(ctx.process(), ctx.env(), out.at(), &out.encoded(at)).or_fault()? {
        Ok(()) => ctx.fail(WinError::SUCCESS, TRUE),
        Err(_fault @ sake_cpu::exec::MemFault { .. }) => {
            let _freed = ctx.heap_free(at);
            ctx.fail(WinError::INVALID_PARAMETER, FALSE)
        }
    }
}

/// `CredDelete(名前, 種類, 旗)`。
///
/// # 契約
/// - 拒む: [`string`] と同じ
/// - 後: 消して最後のエラーを 0 にして TRUE。断れば何も変えず FALSE @test(sake::guests credstore::the_default_host_matches_windows) @test(sake::guests rawptr::the_default_host_matches_windows)
fn delete(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, (target, kind, flags): (Va, Number, Number)) -> Result<Reply, End> {
    let target = match string(ctx, api, chars, target)? {
        Ok(target) => target,
        Err(Fault) => return ctx.fail(WinError::INVALID_PARAMETER, FALSE),
    };
    match ctx.dll_mut().credentials.delete(Named { target: target.as_deref(), kind: kind.0, flags: flags.0 }) {
        Ok(()) => ctx.fail(WinError::SUCCESS, TRUE),
        Err(refusal) => ctx.fail(code(refusal), FALSE),
    }
}

/// 数と表の受け取り先へ 0 を書く。実機はほかの引数を調べる前に書き、書けなければ例外になる
/// (guest/rawptr.golden の CredEnumerateW.count・CredReadDomainCredentialsW.count)。
fn clear(ctx: &mut Ctx<'_, '_, Advapi32>, (count, out): (Va, WordOut)) -> Result<Result<(), Reply>, End> {
    if let Err(reply) = ctx.write_or_raise(count, &0_u32.to_le_bytes())? {
        return Ok(Err(reply));
    }
    ctx.write_or_raise(out.at(), &out.encoded(0))
}

/// 引いた資格情報の並びを、並べる形にする。
fn listed(ctx: &Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, found: Result<Vec<Found<'_>>, Refusal>) -> Result<Result<Vec<Credential>, Refusal>, End> {
    Ok(match found {
        Ok(found) => Ok(found.iter().map(|one| rendered(ctx, api, chars, one)).collect::<Result<_, _>>()?),
        Err(refusal) => Err(refusal),
    })
}

/// 列挙の答えを書く。
///
/// # 契約
/// - 拒む: [`block`] と同じ
/// - 後: 一つ以上あれば数と表の番地を書いて最後のエラーを 0 にして TRUE、断れば FALSE @test(sake::guests credstore::the_default_host_matches_windows)
fn answer(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, list: Result<Vec<Credential>, Refusal>, (count, out): (Va, WordOut)) -> Result<Reply, End> {
    let list = match list {
        Ok(list) => list,
        Err(refusal) => return ctx.fail(code(refusal), FALSE),
    };
    let number = sake_num::len32(list.len()).ok_or(unsupported(api, Advapi32Case::HeapExhausted))?;
    let at = match block(ctx, api, &list, true)? {
        Ok(at) => at,
        Err(reply) => return Ok(reply),
    };
    if let Err(reply) = ctx.write_or_raise(count, &number.to_le_bytes())? {
        return Ok(reply);
    }
    if let Err(reply) = ctx.write_or_raise(out.at(), &out.encoded(at))? {
        return Ok(reply);
    }
    ctx.fail(WinError::SUCCESS, TRUE)
}

/// `CredEnumerate(絞り込み, 旗, 数, 表)`。
///
/// # 契約
/// - 拒む: [`string`] と [`block`] と同じ
/// - 後: 受け取り先へ 0 を書いてから [`answer`]。触れない絞り込みは ERROR_INVALID_PARAMETER @test(sake::guests credstore::the_default_host_matches_windows) @test(sake::guests rawptr::the_default_host_matches_windows)
fn enumerate(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, (filter, flags, count, out): (Va, Number, Va, WordOut)) -> Result<Reply, End> {
    if let Err(reply) = clear(ctx, (count, out))? {
        return Ok(reply);
    }
    let filter = match string(ctx, api, chars, filter)? {
        Ok(filter) => filter,
        Err(Fault) => return ctx.fail(WinError::INVALID_PARAMETER, FALSE),
    };
    let found = ctx.dll().credentials.enumerate(filter.as_deref(), flags.0);
    let list = listed(ctx, api, chars, found)?;
    answer(ctx, api, list, (count, out))
}

/// TARGET_INFORMATION の TargetName。NULL の構造体は `None`。
fn asked_name(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, info: Va) -> Read<Option<Vec<u16>>> {
    if info.get() == 0 {
        return Ok(Ok(None));
    }
    match pointer(ctx, info)? {
        Ok(name) => string(ctx, api, chars, Va::new(name)),
        Err(fault) => Ok(Err(fault)),
    }
}

/// `CredReadDomainCredentials(TARGET_INFORMATION, 旗, 数, 表)`。TargetName だけを引く。
///
/// # 契約
/// - 拒む: [`string`] と [`block`] と同じ
/// - 後: 受け取り先へ 0 を書いてから [`answer`]。触れない構造体と名前は ERROR_INVALID_PARAMETER @test(sake::guests credstore::the_default_host_matches_windows) @test(sake::guests rawptr::the_default_host_matches_windows)
fn domain(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, (info, flags, count, out): (TargetInformationAt, Number, Va, WordOut)) -> Result<Reply, End> {
    let info = info.at();
    if let Err(reply) = clear(ctx, (count, out))? {
        return Ok(reply);
    }
    let target = match asked_name(ctx, api, chars, info)? {
        Ok(target) => target,
        Err(Fault) => return ctx.fail(WinError::INVALID_PARAMETER, FALSE),
    };
    let found = ctx.dll().credentials.domain(target.as_deref(), flags.0);
    let list = listed(ctx, api, chars, found)?;
    answer(ctx, api, list, (count, out))
}

/// [`write`] (A 版)。
fn cred_write_a(ctx: &mut Ctx<'_, '_, Advapi32>, args: (CredentialAt, Number)) -> Result<Reply, End> {
    write(ctx, "CredWriteA", Chars::Ansi, args)
}

/// [`write`] (W 版)。
fn cred_write_w(ctx: &mut Ctx<'_, '_, Advapi32>, args: (CredentialAt, Number)) -> Result<Reply, End> {
    write(ctx, "CredWriteW", Chars::Wide, args)
}

/// [`read`] (A 版)。
fn cred_read_a(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Va, Number, Number, WordOut)) -> Result<Reply, End> {
    read(ctx, "CredReadA", Chars::Ansi, args)
}

/// [`read`] (W 版)。
fn cred_read_w(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Va, Number, Number, WordOut)) -> Result<Reply, End> {
    read(ctx, "CredReadW", Chars::Wide, args)
}

/// [`delete`] (A 版)。
fn cred_delete_a(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Va, Number, Number)) -> Result<Reply, End> {
    delete(ctx, "CredDeleteA", Chars::Ansi, args)
}

/// [`delete`] (W 版)。
fn cred_delete_w(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Va, Number, Number)) -> Result<Reply, End> {
    delete(ctx, "CredDeleteW", Chars::Wide, args)
}

/// [`enumerate`] (A 版)。
fn cred_enumerate_a(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Va, Number, Va, WordOut)) -> Result<Reply, End> {
    enumerate(ctx, "CredEnumerateA", Chars::Ansi, args)
}

/// [`enumerate`] (W 版)。
fn cred_enumerate_w(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Va, Number, Va, WordOut)) -> Result<Reply, End> {
    enumerate(ctx, "CredEnumerateW", Chars::Wide, args)
}

/// [`domain`] (A 版)。
fn cred_read_domain_credentials_a(ctx: &mut Ctx<'_, '_, Advapi32>, args: (TargetInformationAt, Number, Va, WordOut)) -> Result<Reply, End> {
    domain(ctx, "CredReadDomainCredentialsA", Chars::Ansi, args)
}

/// [`domain`] (W 版)。
fn cred_read_domain_credentials_w(ctx: &mut Ctx<'_, '_, Advapi32>, args: (TargetInformationAt, Number, Va, WordOut)) -> Result<Reply, End> {
    domain(ctx, "CredReadDomainCredentialsW", Chars::Wide, args)
}
