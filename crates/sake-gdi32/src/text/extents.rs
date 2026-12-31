//! UTF-16 の文字列の幅と高さの関数の表 ([`sake_gdi32_core::textspan`]) と、描く関数の引くゲストの文字列の読み出し。

use sake::end::End;
use sake::guest::Va;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use sake::win::ctx::Ctx;
use sake_gdi32_core::runs::utf16_bytes;
use sake_gdi32_core::textspan;

use super::tables::lettered;
use crate::Gdi;
use crate::cases::Gdi32Case;

/// 文字列の寸法の W の関数。
pub static APIS: [Api; 3] = [
    api!(Gdi32, "GetTextExtentPointW", pure(lettered) textspan::get_text_extent_point32_w),
    api!(Gdi32, "GetTextExtentPoint32W", pure(lettered) textspan::get_text_extent_point32_w),
    api!(Gdi32, "GetTextExtentExPointW", pure(lettered) textspan::get_text_extent_ex_point_w),
];

/// ゲストの文字列。
///
/// # 契約
/// - 拒む: 負の長さ、読めない文字列なら `End`
/// - 後: `len` 個の単位 @test(sake::guests textspan::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, u32) -> Result<Vec<u16>, End>)]
pub(super) fn read_units(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, text: u32, len: u32) -> Result<Vec<u16>, End> {
    if len.cast_signed() < 0 {
        return Err(unsupported(api, Gdi32Case::NegativeLength));
    }
    if len == 0 {
        return Ok(Vec::new());
    }
    let bytes = utf16_bytes(len).ok_or(unsupported(api, Gdi32Case::TooWide))?;
    let bytes = abi::read_vec(ctx.core().process, ctx.env(), Va::new(text), bytes).or_unsupported(api, Gdi32Case::UnreadableString)?;
    Ok(bytes.as_chunks::<2>().0.iter().map(|unit| u16::from_le_bytes(*unit)).collect())
}

/// ゲストの A の文字列のバイト。
///
/// # 契約
/// - 拒む: 負の長さ、読めない文字列なら `End`
/// - 後: `len` バイト @test(sake::guests gditext::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
pub(super) fn read_bytes(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, text: u32, len: u32) -> Result<Vec<u8>, End> {
    if len.cast_signed() < 0 {
        return Err(unsupported(api, Gdi32Case::NegativeLength));
    }
    if len == 0 {
        return Ok(Vec::new());
    }
    let len = usize::try_from(len).map_err(|_| unsupported(api, Gdi32Case::TooWide))?;
    abi::read_vec(ctx.core().process, ctx.env(), Va::new(text), len).or_unsupported(api, Gdi32Case::UnreadableString)
}
