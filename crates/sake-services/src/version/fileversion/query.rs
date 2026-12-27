//! VerQueryValue。

use sake_version_core::answers::ascii_unit;
use sake_version_core::tree::{ansi_text, compares, find};
use crate::version::cases::VersionCase;
use sake::win::env::abi::{self, Guest};
use sake::win::api::{FALSE, TRUE, unsupported};
use sake::win::error::WinError;
use sake_kernel32::folders::{Chars, read_name};
use sake::win::ctx::Ctx;
use sake_version_core::places::{Base, Tree};
use crate::version::Version;
use sake::win::Reply;
use sake::end::End;
use sake::guest::Va;
use super::{SIGNATURE};

/// 道筋の名前の上限 (終わりの 0 を含めない)。
pub(super) const SUB_LIMIT: usize = 259;

/// VerQueryValueW の道筋 (UTF-16) を読み、ASCII だけならそのバイトの列にする。
///
/// # 契約
/// - 拒む: NULL の道筋、上限より長いか ASCII でない道筋は `Unsupported`
/// - 後: 読めればバイトの列、読めなければ access violation の答え @test(sake::guests verinfow::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
#[flux_rs::spec(fn(&mut Ctx<Version>, &str, u32) -> Result<Result<Vec<u8>, Reply>, End>)]
pub(super) fn read_wide_sub(ctx: &mut Ctx<'_, '_, Version>, api: &'static str, sub: u32) -> Result<Result<Vec<u8>, Reply>, End> {
    let at = ctx.at();
    if sub == 0 {
        return Err(unsupported(api, sake::win::cases::Kernel32Case::NullName));
    }
    let path = match abi::read_wide(ctx.process(), ctx.env(), Va::new(sub), SUB_LIMIT.saturating_add(1)).or_fault()? {
        Ok(Some(path)) => path,
        Ok(None) => return Err(unsupported(api, VersionCase::LongOrNonAsciiPath)),
        Err(fault) => return Ok(Err(Reply::Raise(sake::win::access_violation(at.eip, fault)))),
    };
    path.units().iter().map(|unit| ascii_unit(*unit)).collect::<Option<Vec<u8>>>().map(Ok).ok_or(unsupported(api, VersionCase::LongOrNonAsciiPath))
}

/// VerQueryValueA・W (`chars` の道筋と文字の値) の答え。
///
/// # 契約
/// - 拒む: NULL の入れ物か道筋、ASCII でない道筋、"FE2X" の印の無い入れ物の文字の値 (A 版)、壊れた木、空か ASCII でない文字の値 (A 版)、読めないか書けない場所は `Unsupported`
/// - 後: 見つかれば値の位置 (A 版の文字の値は ANSI の写しを書いたその位置、W 版は木の中の UTF-16 の値の位置) と wValueLength を書いて TRUE と最後のエラー 0。無ければ長さの出力に 0 を書いて FALSE と ERROR_RESOURCE_TYPE_NOT_FOUND @test(sake::guests krkrpaths::the_default_host_matches_windows) @test(sake::guests verinfow::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Version>, &str, Chars, (u32, u32), (u32, u32)) -> Result<Reply, End>)]
pub(super) fn query_value(ctx: &mut Ctx<'_, '_, Version>, api: &'static str, chars: Chars, (block, sub): (u32, u32), (value, len): (u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    if block == 0 {
        return Err(unsupported(api, VersionCase::NullBuffer));
    }
    let read = match chars {
        Chars::Ansi => read_name(ctx.process(), ctx.env(), at, api, sub)?,
        Chars::Wide => read_wide_sub(ctx, api, sub)?,
    };
    let path = match read {
        Ok(path) => path,
        Err(reply) => return Ok(reply),
    };
    if path.len() > SUB_LIMIT || !path.is_ascii() {
        return Err(unsupported(api, VersionCase::LongOrNonAsciiPath));
    }
    let mut head = [0u8; 2];
    if abi::read_into(ctx.process(), ctx.env(), Va::new(block), &mut head).or_fault()?.is_err() {
        return Err(unsupported(api, VersionCase::UnreadableBuffer));
    }
    let tree_len = usize::from(u16::from_le_bytes(head));
    let Ok(tree) = abi::read_vec(ctx.process(), ctx.env(), Va::new(block), tree_len).or_fault()? else {
        return Err(unsupported(api, VersionCase::UnreadableBuffer));
    };
    if compares(&tree, &path) {
        crate::version::needs::names_compared(ctx);
    }
    let Some(found) = find(&tree, &path).map_err(|_| unsupported(api, VersionCase::BrokenVersionInfo))? else {
        if abi::write_u32(ctx.process(), ctx.env(), Va::new(len), 0).or_fault()?.is_err() {
            return Err(unsupported(api, VersionCase::UnwritableLengthOut));
        }
        return ctx.fail(WinError::RESOURCE_TYPE_NOT_FOUND, FALSE);
    };
    let offset = if found.text && chars == Chars::Ansi {
        let mut mark = [0u8; SIGNATURE.len()];
        let tree_at = Tree { block: Base(block), len: tree_len, mark_len: SIGNATURE.len() };
        let end = tree_at.mark().ok_or(unsupported(api, VersionCase::ValuePosition))?;
        if abi::read_into(ctx.process(), ctx.env(), Va::new(end), &mut mark).or_fault()?.is_err() || mark != SIGNATURE {
            return Err(unsupported(api, VersionCase::BufferWithoutFe2x));
        }
        let ansi = ansi_text(&tree, found).ok_or(unsupported(api, VersionCase::EmptyOrNonAsciiValue))?;
        let copy = tree_at.copy_of(found.at).ok_or(unsupported(api, VersionCase::ValuePosition))?;
        if abi::write_bytes(ctx.process(), ctx.env(), Va::new(copy.address), &ansi).or_fault()?.is_err() {
            return Err(unsupported(api, VersionCase::UnwritableBuffer));
        }
        copy.offset
    } else {
        u32::try_from(found.at).map_err(|_| unsupported(api, VersionCase::ValuePosition))?
    };
    if abi::write_u32(ctx.process(), ctx.env(), Va::new(value), Base(block).plus(offset)).or_fault()?.is_err() {
        return Err(unsupported(api, VersionCase::UnwritableValueOut));
    }
    if abi::write_u32(ctx.process(), ctx.env(), Va::new(len), u32::from(found.len)).or_fault()?.is_err() {
        return Err(unsupported(api, VersionCase::UnwritableLengthOut));
    }
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: [`query_value`] の拒むもの
/// - 後: [`query_value`] の ANSI の答え @test(sake::guests krkrpaths::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`query_value`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Version>, (Va, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn ver_query_value_a(ctx: &mut Ctx<'_, '_, Version>, (block, sub, value, len): (Va, Va, Va, Va)) -> Result<Reply, End> {
    query_value(ctx, "VerQueryValueA", Chars::Ansi, (block.get(), sub.get()), (value.get(), len.get()))
}

/// # 契約
/// - 拒む: [`query_value`] の拒むもの
/// - 後: [`query_value`] の UTF-16 の答え @test(sake::guests verinfow::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`query_value`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Version>, (Va, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn ver_query_value_w(ctx: &mut Ctx<'_, '_, Version>, (block, sub, value, len): (Va, Va, Va, Va)) -> Result<Reply, End> {
    query_value(ctx, "VerQueryValueW", Chars::Wide, (block.get(), sub.get()), (value.get(), len.get()))
}
