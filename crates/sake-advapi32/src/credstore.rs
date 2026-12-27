//! 資格情報の書き込み・読み出し・列挙・削除 (`CredWriteA/W`・`CredReadA/W`・`CredDeleteA/W`・`CredEnumerateA/W`・
//! `CredReadDomainCredentialsA/W`)。
//!
//! 置き場の規則は `sake_advapi32_core::store`。ここはゲストの構造体と文字列を読み、答えを書く。A 版は文字列を既定の
//! コードページで UTF-16 に直して置き、返すときに戻す。blob と属性の値はそのままのバイト。

use sake::end::End;
use sake::guest::{Va, le_bytes};
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use sake::win::args::Number;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_advapi32_core::store::image::{Attribute, Credential, image};
use sake_advapi32_core::store::{Draft, Found, MOST_ATTRIBUTES, MOST_BLOB, MOST_VALUE, Refusal};

use crate::cases::Advapi32Case;
use crate::{Advapi32, needs};

/// 関数の表。
pub static APIS: [Api; 10] = [
    api!(Advapi32, "CredDeleteA", cred_delete_a),
    api!(Advapi32, "CredDeleteW", cred_delete_w),
    api!(Advapi32, "CredEnumerateA", cred_enumerate_a),
    api!(Advapi32, "CredEnumerateW", cred_enumerate_w),
    api!(Advapi32, "CredReadA", cred_read_a),
    api!(Advapi32, "CredReadDomainCredentialsA", cred_read_domain_credentials_a),
    api!(Advapi32, "CredReadDomainCredentialsW", cred_read_domain_credentials_w),
    api!(Advapi32, "CredReadW", cred_read_w),
    api!(Advapi32, "CredWriteA", cred_write_a),
    api!(Advapi32, "CredWriteW", cred_write_w),
];

/// 読む文字列の長さの上限。どの欄の上限よりも長い。
const LONGEST: usize = 32_768;

/// 文字列の形。
#[derive(Clone, Copy)]
enum Chars {
    Ansi,
    Wide,
}

/// 値か、呼んだ側へ返す返事。
type Read<T> = Result<Result<T, Reply>, End>;

/// 値を取り出し、返事ならそのまま返す。
macro_rules! take {
    ($value:expr) => {
        match $value {
            Ok(value) => value,
            Err(reply) => return Ok(Err(reply)),
        }
    };
}

/// 断る理由の Windows のエラー。
fn code(refusal: Refusal) -> WinError {
    match refusal {
        Refusal::Parameter => WinError::INVALID_PARAMETER,
        Refusal::Flags => WinError::code::<1004>(),
        Refusal::NotFound => WinError::code::<1168>(),
        Refusal::UserName => WinError::code::<2202>(),
        Refusal::StubData => WinError::code::<1783>(),
        Refusal::Bound => WinError::code::<1734>(),
        Refusal::NoCertificate => WinError::code::<0x8010_002C>(),
    }
}

/// 番地 `at` の、0 で終わる文字列。NULL は `None`。
///
/// # 契約
/// - 拒む: [`LONGEST`] を超える文字列と、変換できない A 版の文字列は `Unsupported`
/// - 後: UTF-16 の単位。読めなければ例外の返事 @test(sake::guests credstore::the_default_host_matches_windows) @test(sake::guests rawptr::the_default_host_matches_windows)
fn string(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, at: Va) -> Read<Option<Vec<u16>>> {
    if at.get() == 0 {
        return Ok(Ok(None));
    }
    let long = || unsupported(api, Advapi32Case::CredentialTextOver32k);
    let raised = ctx.at();
    match chars {
        Chars::Wide => {
            let units = take!(abi::read_wide(ctx.process(), ctx.env(), at, LONGEST).or_raise(raised)?);
            Ok(Ok(Some(units.ok_or_else(long)?.units().to_vec())))
        }
        Chars::Ansi => {
            let bytes = take!(abi::read_name(ctx.process(), ctx.env(), at, LONGEST, long()).or_raise(raised)?);
            Ok(Ok(Some(needs::wide(ctx, &bytes).ok_or(unsupported(api, Advapi32Case::UnreadableName))?)))
        }
    }
}

/// 番地 `at` からの `size` バイト。`size` が `most` を超えれば、超える長さの 0 の並び (置き場が断る)。
fn bytes(ctx: &mut Ctx<'_, '_, Advapi32>, at: u32, size: u32, most: usize) -> Read<Vec<u8>> {
    let size = sake::guest::host_len(size);
    if size > most {
        return Ok(Ok(vec![0; most.saturating_add(1)]));
    }
    ctx.read_vec_or_raise(Va::new(at), size)
}

/// 番地 `at` の CREDENTIAL。
///
/// # 契約
/// - 拒む: [`string`] と同じ
/// - 後: 中身。読めなければ例外の返事。上限を超える数と大きさは、超えたまま置き場へ渡す @test(sake::guests credstore::the_default_host_matches_windows) @test(sake::guests rawptr::the_default_host_matches_windows)
fn draft(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, at: Va) -> Read<Draft> {
    let [flags, kind, target, comment, _, _, size, blob, persist, count, list, alias, user] = take!(ctx.read_or_raise::<[u32; 13]>(at)?);
    let target = take!(string(ctx, api, chars, Va::new(target))?);
    let comment = take!(string(ctx, api, chars, Va::new(comment))?);
    let blob = take!(bytes(ctx, blob, size, MOST_BLOB)?);
    let mut attributes = Vec::new();
    let mut row = Va::new(list);
    for _ in 0..count.min(MOST_ATTRIBUTES.saturating_add(1)) {
        if count > MOST_ATTRIBUTES {
            attributes.push((None, 0, Vec::new()));
            continue;
        }
        let [keyword, flags, size, value] = take!(ctx.read_or_raise::<[u32; 4]>(row)?);
        let keyword = take!(string(ctx, api, chars, Va::new(keyword))?);
        let value = take!(bytes(ctx, value, size, MOST_VALUE)?);
        attributes.push((keyword, flags, value));
        row = row.wrapping_add(16);
    }
    let alias = take!(string(ctx, api, chars, Va::new(alias))?);
    let user = take!(string(ctx, api, chars, Va::new(user))?);
    Ok(Ok(Draft { flags, kind, persist, target, comment, blob, attributes, alias, user }))
}

/// 終わりの 0 を付けた、呼んだ側の形のバイトの並び。
fn encode(ctx: &Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, units: &[u16]) -> Result<Vec<u8>, End> {
    let units = [units, &[0]].concat();
    match chars {
        Chars::Wide => Ok(le_bytes(&units)),
        Chars::Ansi => sake::win::kernel32::codepage::ansi(&units, ctx.core().code_page).ok_or(unsupported(api, Advapi32Case::UnreadableName)),
    }
}

/// 引いた資格情報を並べる形にする。`all` は列挙の全部を並べる旗。
fn rendered(ctx: &Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, found: &Found<'_>, all: bool) -> Result<Credential, End> {
    let stored = found.stored;
    let optional = |value: &Option<Vec<u16>>| value.as_ref().map(|value| encode(ctx, api, chars, value)).transpose();
    let mut attributes = Vec::with_capacity(stored.attributes.len());
    for attribute in &stored.attributes {
        attributes.push(Attribute { keyword: encode(ctx, api, chars, &attribute.keyword)?, flags: attribute.flags, value: attribute.value.clone() });
    }
    Ok(Credential {
        flags: found.flags,
        kind: stored.kind.number(),
        target: encode(ctx, api, chars, &stored.listed_name(all))?,
        comment: optional(&stored.comment)?,
        written: stored.written,
        blob: stored.returned_blob().to_vec(),
        persist: stored.persist.number(),
        attributes,
        alias: optional(&stored.alias)?,
        user: optional(&stored.user)?,
    })
}

/// `list` を新しいブロックに並べて番地を返す。
///
/// # 契約
/// - 拒む: ヒープが尽きれば `Unsupported`
/// - 後: ブロックの番地。CredFree で返せる @test(sake::guests credstore::the_default_host_matches_windows)
fn block(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, list: &[Credential], table: bool) -> Read<u32> {
    let full = || unsupported(api, Advapi32Case::HeapExhausted);
    let len = image(0, list, table).ok_or_else(full)?.len();
    let size = sake_num::len32(len).ok_or_else(full)?;
    let at = ctx.heap_alloc(size)?.ok_or_else(full)?;
    let bytes = image(at, list, table).ok_or_else(full)?;
    take!(ctx.write_or_raise(Va::new(at), &bytes)?);
    Ok(Ok(at))
}

/// `CredWrite(構造体, 旗)`。
///
/// # 契約
/// - 拒む: [`draft`] と同じ
/// - 後: 置き場へ書いて最後のエラーを 0 にして TRUE。断れば置き場を変えず、その理由の FALSE @test(sake::guests credstore::the_default_host_matches_windows)
fn write(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, (credential, flags): (Va, Number)) -> Result<Reply, End> {
    if credential.get() == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let draft = match draft(ctx, api, chars, credential)? {
        Ok(draft) => draft,
        Err(reply) => return Ok(reply),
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
/// - 後: 新しいブロックの番地を書いて最後のエラーを 0 にして TRUE。断れば受け取り先に触れず FALSE @test(sake::guests credstore::the_default_host_matches_windows) @test(sake::guests rawptr::the_default_host_matches_windows)
fn read(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, (target, kind, flags, out): (Va, Number, Number, Va)) -> Result<Reply, End> {
    let target = match string(ctx, api, chars, target)? {
        Ok(target) => target,
        Err(reply) => return Ok(reply),
    };
    let found = match ctx.dll().credentials.read(target.as_deref(), kind.0, flags.0) {
        Ok(found) => rendered(ctx, api, chars, &found, false)?,
        Err(refusal) => return ctx.fail(code(refusal), FALSE),
    };
    let at = match block(ctx, api, &[found], false)? {
        Ok(at) => at,
        Err(reply) => return Ok(reply),
    };
    if let Err(reply) = ctx.write_or_raise(out, &at.to_le_bytes())? {
        return Ok(reply);
    }
    ctx.fail(WinError::SUCCESS, TRUE)
}

/// `CredDelete(名前, 種類, 旗)`。
///
/// # 契約
/// - 拒む: [`string`] と同じ
/// - 後: 消して最後のエラーを 0 にして TRUE。断れば何も変えず FALSE @test(sake::guests credstore::the_default_host_matches_windows) @test(sake::guests rawptr::the_default_host_matches_windows)
fn delete(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, (target, kind, flags): (Va, Number, Number)) -> Result<Reply, End> {
    let target = match string(ctx, api, chars, target)? {
        Ok(target) => target,
        Err(reply) => return Ok(reply),
    };
    match ctx.dll_mut().credentials.delete(target.as_deref(), kind.0, flags.0) {
        Ok(()) => ctx.fail(WinError::SUCCESS, TRUE),
        Err(refusal) => ctx.fail(code(refusal), FALSE),
    }
}

/// 列挙の答えを書く。数と番地の表の受け取り先へは、断るときも 0 を書く。
///
/// # 契約
/// - 拒む: [`block`] と同じ
/// - 後: 一つ以上あれば数と表の番地を書いて最後のエラーを 0 にして TRUE、断れば 0 を書いて FALSE。NULL の受け取り先は ERROR_INVALID_PARAMETER の FALSE @test(sake::guests credstore::the_default_host_matches_windows) @test(sake::guests rawptr::the_default_host_matches_windows)
fn answer(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, list: Result<Vec<Credential>, Refusal>, (count, out): (Va, Va)) -> Result<Reply, End> {
    let (number, at, refusal) = match list {
        Ok(list) => {
            let number = sake_num::len32(list.len()).ok_or(unsupported(api, Advapi32Case::HeapExhausted))?;
            match block(ctx, api, &list, true)? {
                Ok(at) => (number, at, None),
                Err(reply) => return Ok(reply),
            }
        }
        Err(refusal) => (0, 0, Some(refusal)),
    };
    if let Err(reply) = ctx.write_or_raise(count, &number.to_le_bytes())? {
        return Ok(reply);
    }
    if let Err(reply) = ctx.write_or_raise(out, &at.to_le_bytes())? {
        return Ok(reply);
    }
    match refusal {
        None => ctx.fail(WinError::SUCCESS, TRUE),
        Some(refusal) => ctx.fail(code(refusal), FALSE),
    }
}

/// 引いた資格情報の並びを、並べる形にする。
fn listed(ctx: &Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, found: Result<Vec<Found<'_>>, Refusal>, all: bool) -> Result<Result<Vec<Credential>, Refusal>, End> {
    Ok(match found {
        Ok(found) => Ok(found.iter().map(|one| rendered(ctx, api, chars, one, all)).collect::<Result<_, _>>()?),
        Err(refusal) => Err(refusal),
    })
}

/// `CredEnumerate(絞り込み, 旗, 数, 表)`。
///
/// # 契約
/// - 拒む: [`string`] と [`block`] と同じ
/// - 後: [`answer`] の通り @test(sake::guests credstore::the_default_host_matches_windows) @test(sake::guests rawptr::the_default_host_matches_windows)
fn enumerate(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, (filter, flags, count, out): (Va, Number, Va, Va)) -> Result<Reply, End> {
    if count.get() == 0 || out.get() == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let filter = match string(ctx, api, chars, filter)? {
        Ok(filter) => filter,
        Err(reply) => return Ok(reply),
    };
    let found = ctx.dll().credentials.enumerate(filter.as_deref(), flags.0);
    let list = listed(ctx, api, chars, found, flags.0 != 0)?;
    answer(ctx, api, list, (count, out))
}

/// `CredReadDomainCredentials(TARGET_INFORMATION, 旗, 数, 表)`。TargetName だけを引く。
///
/// # 契約
/// - 拒む: [`string`] と [`block`] と同じ
/// - 後: [`answer`] の通り @test(sake::guests credstore::the_default_host_matches_windows) @test(sake::guests rawptr::the_default_host_matches_windows)
fn domain(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, (info, flags, count, out): (Va, Number, Va, Va)) -> Result<Reply, End> {
    if info.get() == 0 || count.get() == 0 || out.get() == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let name = match ctx.read_or_raise::<u32>(info)? {
        Ok(name) => name,
        Err(reply) => return Ok(reply),
    };
    let target = match string(ctx, api, chars, Va::new(name))? {
        Ok(target) => target,
        Err(reply) => return Ok(reply),
    };
    let found = ctx.dll().credentials.domain(target.as_deref(), flags.0);
    let list = listed(ctx, api, chars, found, false)?;
    answer(ctx, api, list, (count, out))
}

/// [`write`] (A 版)。
fn cred_write_a(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Va, Number)) -> Result<Reply, End> {
    write(ctx, "CredWriteA", Chars::Ansi, args)
}

/// [`write`] (W 版)。
fn cred_write_w(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Va, Number)) -> Result<Reply, End> {
    write(ctx, "CredWriteW", Chars::Wide, args)
}

/// [`read`] (A 版)。
fn cred_read_a(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Va, Number, Number, Va)) -> Result<Reply, End> {
    read(ctx, "CredReadA", Chars::Ansi, args)
}

/// [`read`] (W 版)。
fn cred_read_w(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Va, Number, Number, Va)) -> Result<Reply, End> {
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
fn cred_enumerate_a(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Va, Number, Va, Va)) -> Result<Reply, End> {
    enumerate(ctx, "CredEnumerateA", Chars::Ansi, args)
}

/// [`enumerate`] (W 版)。
fn cred_enumerate_w(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Va, Number, Va, Va)) -> Result<Reply, End> {
    enumerate(ctx, "CredEnumerateW", Chars::Wide, args)
}

/// [`domain`] (A 版)。
fn cred_read_domain_credentials_a(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Va, Number, Va, Va)) -> Result<Reply, End> {
    domain(ctx, "CredReadDomainCredentialsA", Chars::Ansi, args)
}

/// [`domain`] (W 版)。
fn cred_read_domain_credentials_w(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Va, Number, Va, Va)) -> Result<Reply, End> {
    domain(ctx, "CredReadDomainCredentialsW", Chars::Wide, args)
}
