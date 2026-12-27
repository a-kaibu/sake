//! ゲストの資格情報の構造体と文字列の読み書き。

use sake::end::End;
use sake::guest::{le_bytes, Va};
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_advapi32_core::store::header::{Header, Row};
use sake_advapi32_core::store::{Draft, Found, MOST_ATTRIBUTES, MOST_BLOB, MOST_VALUE, Refusal};
use sake_advapi32_core::store::image::{Attribute, Credential, Sizes, image};

use crate::{Advapi32, needs};
use crate::cases::Advapi32Case;

/// 読む文字列の長さの上限。どの欄の上限よりも長い。
const LONGEST: usize = 32_768;

/// 文字列の形。
#[derive(Clone, Copy)]
pub(super) enum Chars {
    Ansi,
    Wide,
}

/// 値か、引数のメモリに触れられないこと。実機は引数の例外を自分で受けて ERROR_INVALID_PARAMETER にする
/// (guest/rawptr.golden の CredWrite*・CredRead*・CredDelete*)。
pub(super) type Read<T> = Result<Result<T, Fault>, End>;

/// 引数のメモリに触れられない。
pub(super) struct Fault;

/// [`Read`] の値を取り出し、触れなければそのまま返す。
macro_rules! take {
    ($value:expr) => {
        match $value {
            Ok(value) => value,
            Err(Fault) => return Ok(Err(Fault)),
        }
    };
}

/// ゲストのメモリを読んだ値を取り出し、触れなければ [`Fault`] を返す。
macro_rules! touch {
    ($value:expr) => {
        match $value {
            Ok(value) => value,
            Err(_fault @ sake_cpu::exec::MemFault { .. }) => return Ok(Err(Fault)),
        }
    };
}

/// 断る理由の Windows のエラー。
pub(super) const fn code(refusal: Refusal) -> WinError {
    match refusal {
        Refusal::Parameter => WinError::INVALID_PARAMETER,
        Refusal::Flags => WinError::code::<1004>(),
        Refusal::NotFound => WinError::code::<1168>(),
        Refusal::UserName => WinError::code::<2202>(),
        Refusal::TooLarge => WinError::code::<1783>(),
        Refusal::Bound => WinError::code::<1734>(),
        Refusal::NoCertificate => WinError::code::<0x8010_002C>(),
    }
}

/// 番地 `at` の、0 で終わる文字列。NULL は `None`。
///
/// # 契約
/// - 拒む: [`LONGEST`] を超える文字列と、変換できない A 版の文字列は `Unsupported`
/// - 後: UTF-16 の単位。読めなければ [`Fault`] @test(sake::guests credstore::the_default_host_matches_windows) @test(sake::guests rawptr::the_default_host_matches_windows)
pub(super) fn string(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, at: Va) -> Read<Option<Vec<u16>>> {
    if at.get() == 0 {
        return Ok(Ok(None));
    }
    let long = || unsupported(api, Advapi32Case::CredentialTextOver32k);
    match chars {
        Chars::Wide => {
            let units = touch!(abi::read_wide(ctx.process(), ctx.env(), at, LONGEST).or_fault()?);
            Ok(Ok(Some(units.ok_or_else(long)?.units().to_vec())))
        }
        Chars::Ansi => {
            let bytes = touch!(abi::read_name(ctx.process(), ctx.env(), at, LONGEST, long()).or_fault()?);
            Ok(Ok(Some(needs::wide(ctx, &bytes).ok_or(unsupported(api, Advapi32Case::UnreadableName))?)))
        }
    }
}

/// 番地 `at` の固定の大きさの値。
pub(super) fn value<T: abi::Layout>(ctx: &mut Ctx<'_, '_, Advapi32>, at: Va) -> Read<T> {
    Ok(Ok(touch!(abi::read_value::<T>(ctx.process(), ctx.env(), at).or_fault()?)))
}

/// 番地 `at` からの `size` バイト。`size` が `most` を超えれば、超える長さの 0 の並び (置き場が断る)。
pub(super) fn bytes(ctx: &mut Ctx<'_, '_, Advapi32>, at: u32, size: u32, most: usize) -> Read<Vec<u8>> {
    let size = sake::guest::host_len(size);
    if size > most {
        return Ok(Ok(vec![0; most.saturating_add(1)]));
    }
    Ok(Ok(touch!(abi::read_vec(ctx.process(), ctx.env(), Va::new(at), size).or_fault()?)))
}

/// 番地 `at` の、呼んだ側の番地の幅の番地。4 GiB より先は触れられない。
pub(super) fn pointer(ctx: &mut Ctx<'_, '_, Advapi32>, at: Va) -> Read<u32> {
    if ctx.view().is_wide() {
        let wide = take!(value::<u64>(ctx, at)?);
        Ok(u32::try_from(wide).map_err(|_| Fault))
    } else {
        value::<u32>(ctx, at)
    }
}

/// 番地 `at` の欄の並びを、呼んだ側の幅で読む。
fn header(ctx: &mut Ctx<'_, '_, Advapi32>, at: Va) -> Read<Header> {
    let wide = ctx.view().is_wide();
    let header = if wide {
        Header::read(&take!(value::<[u8; 80]>(ctx, at)?), wide)
    } else {
        Header::read(&take!(value::<[u8; 52]>(ctx, at)?), wide)
    };
    Ok(header.ok_or(Fault))
}

/// 番地 `at` の属性の欄を、呼んだ側の幅で読む。
fn attribute(ctx: &mut Ctx<'_, '_, Advapi32>, at: Va) -> Read<Row> {
    let wide = ctx.view().is_wide();
    let row = if wide {
        Row::read(&take!(value::<[u8; 24]>(ctx, at)?), wide)
    } else {
        Row::read(&take!(value::<[u8; 16]>(ctx, at)?), wide)
    };
    Ok(row.ok_or(Fault))
}

/// 番地 `at` の CREDENTIAL。
///
/// # 契約
/// - 拒む: [`string`] と同じ
/// - 後: 中身。読めなければ [`Fault`]。上限を超える数と大きさは、超えたまま置き場へ渡す @test(sake::guests credstore::the_default_host_matches_windows) @test(sake::guests rawptr::the_default_host_matches_windows)
pub(super) fn draft(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, at: Va) -> Read<Draft> {
    let Header { flags, kind, target, comment, size, blob, persist, count, list, alias, user } = take!(header(ctx, at)?);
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
        let Row { keyword, flags, size, value } = take!(attribute(ctx, row)?);
        let keyword = take!(string(ctx, api, chars, Va::new(keyword))?);
        let value = take!(bytes(ctx, value, size, MOST_VALUE)?);
        attributes.push((keyword, flags, value));
        row = if ctx.view().is_wide() { row.wrapping_add(24) } else { row.wrapping_add(16) };
    }
    let alias = take!(string(ctx, api, chars, Va::new(alias))?);
    let user = take!(string(ctx, api, chars, Va::new(user))?);
    Ok(Ok(Draft { flags, kind, persist, target, comment, blob, attributes, alias, user }))
}

/// 終わりの 0 を付けた、呼んだ側の形のバイトの並び。
pub(super) fn encode(ctx: &Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, units: &[u16]) -> Result<Vec<u8>, End> {
    let units = [units, &[0]].concat();
    match chars {
        Chars::Wide => Ok(le_bytes(&units)),
        Chars::Ansi => sake::win::kernel32::codepage::ansi(&units, ctx.core().code_page).ok_or(unsupported(api, Advapi32Case::UnreadableName)),
    }
}

/// 引いた資格情報を並べる形にする。
pub(super) fn rendered(ctx: &Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, found: &Found<'_>) -> Result<Credential, End> {
    let stored = found.stored;
    let optional = |value: &Option<Vec<u16>>| value.as_ref().map(|value| encode(ctx, api, chars, value)).transpose();
    let mut attributes = Vec::with_capacity(stored.attributes.len());
    for attribute in &stored.attributes {
        attributes.push(Attribute { keyword: encode(ctx, api, chars, &attribute.keyword)?, flags: attribute.flags, value: attribute.value.clone() });
    }
    Ok(Credential {
        flags: found.flags,
        kind: stored.kind.number(),
        target: encode(ctx, api, chars, &found.target)?,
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
pub(super) fn block(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, list: &[Credential], table: bool) -> Result<Result<u32, Reply>, End> {
    let full = || unsupported(api, Advapi32Case::HeapExhausted);
    let sizes = Sizes::of(ctx.view().is_wide());
    let len = image(0, list, table, sizes).ok_or_else(full)?.len();
    let size = sake_num::len32(len).ok_or_else(full)?;
    let at = ctx.heap_alloc(size)?.ok_or_else(full)?;
    let bytes = image(at, list, table, sizes).ok_or_else(full)?;
    Ok(ctx.write_or_raise(Va::new(at), &bytes)?.map(|()| at))
}
