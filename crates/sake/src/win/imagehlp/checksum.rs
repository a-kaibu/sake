//! imagehlp の CheckSumMappedFile (実行ファイルの検査和)。
//!
//! 全て Windows 実機 (guest/checksum.golden) で測った。検査和は、16 ビットの語の和の桁上がりを足し戻したものに、長さを足したもの。
//! - 見出し (`MZ` と `PE\0\0`) が像の中に無ければ、全ての語の和を書いて NULL を返す。見出しの後ろの版が 32 ビットでも 64 ビットでもなければ、
//!   二つの検査和を 0 にして NULL。
//! - 見出しがあれば、検査和の欄の 4 バイトを除いた和と、欄の値を書いて、見出しの番地を返す。

use crate::end::End;
use crate::guest::{Va, host_len};
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::ImagehlpCase;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::imagehlp::Imagehlp;

#[cfg(kani)]
mod proofs;

/// 検査和の関数。
pub static APIS: [Api; 1] = [
    api!(Imagehlp, "CheckSumMappedFile", check_sum_mapped_file),
];

/// DOS の見出しのバイト数。
const DOS_SIZE: usize = 0x40;
/// 実行ファイルの見出しの位置の欄。
const NEW_HEADER: usize = 0x3C;
/// 見出しの版の欄の、見出しからの位置 (印と FILE_HEADER の後)。
const MAGIC: usize = 0x18;
/// 検査和の欄の、見出しからの位置。
const FIELD: usize = 0x58;

/// 像の見出しの見つけ方。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Header {
    /// 見出しが無い。
    Missing,
    /// 見出しの版が 32 ビットでも 64 ビットでもない。
    Unknown,
    /// 見出しの位置。
    Found(usize),
}

/// 像 `image` の `at` からの 4 バイト。
///
/// # 契約
/// - 拒む: 像の外なら `None`
/// - 後: リトルエンディアンの語 @kani(checksum_headers_stay_inside)
///
/// 篩型で絞らない: 位置はどの値でも (像の外は None)
#[flux_rs::spec(fn(&[u8], usize) -> Option<u32>)]
fn word(image: &[u8], at: usize) -> Option<u32> {
    let bytes = image.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes(bytes.try_into().ok()?))
}

/// 像 `image` の見出し。
///
/// # 契約
/// - 後: `MZ` と、像の中に FILE_HEADER より後ろまである `PE\0\0` があれば、版で分けた位置。他は `Missing` @kani(checksum_headers_stay_inside) @test(sake::guests checksum::the_default_host_matches_windows)
///
/// 篩型で絞らない: 像はどのバイトの並びでも (読むだけ)
#[flux_rs::spec(fn(&[u8]) -> Header)]
fn header(image: &[u8]) -> Header {
    if image.len() < DOS_SIZE || !image.starts_with(b"MZ") {
        return Header::Missing;
    }
    let Some(at) = word(image, NEW_HEADER).and_then(|at| usize::try_from(at).ok()) else { return Header::Missing };
    if word(image, at) != Some(0x4550) {
        return Header::Missing;
    }
    let Some(magic) = at.checked_add(MAGIC).filter(|magic| *magic < image.len()) else { return Header::Missing };
    let low = image.get(magic).copied();
    let high = image.get(magic.saturating_add(1)).copied();
    if matches!((low, high), (Some(0x0B), Some(0x01 | 0x02) | None)) { Header::Found(at) } else { Header::Unknown }
}

/// 和 `sum` に、`bytes` の 16 ビットの語を足して桁上がりを足し戻す。奇数の終わりの 1 バイトは下の桁。
///
/// # 契約
/// - 後: 1 の補数の和 (16 ビットに収まる) @kani(checksum_order)
///
/// 篩型で絞らない: バイトはどの値でも (足すだけ)
#[flux_rs::spec(fn(u32, &[u8]) -> u32)]
fn summed(sum: u32, bytes: &[u8]) -> u32 {
    let mut sum = sum;
    for pair in bytes.chunks(2) {
        let low = pair.first().copied().map_or(0, u32::from);
        let high = pair.get(1).copied().map_or(0, u32::from);
        sum = folded(sum.wrapping_add(low | (high << 8)));
    }
    sum
}

/// 桁上がりを一度足し戻す。
///
/// # 契約
/// - 後: 上の 16 ビットを下の 16 ビットに足した値 @kani(checksum_order)
///
/// 篩型で絞らない: 語はどの値でも (足すだけ)
#[flux_rs::spec(fn(u32) -> u32)]
const fn folded(sum: u32) -> u32 {
    (sum & 0xFFFF).wrapping_add(sum >> 16)
}

/// 見出しの位置が `at` の像 `image` の、検査和の欄を除いた和。
///
/// # 契約
/// - 拒む: 欄の前で終わる像は `HeaderCutShort`、奇数の位置で奇数の長さの像は `OddHeaderAndLength`
/// - 後: 欄の前の語、欄の後の語の和。奇数の位置なら、欄の直前と像の終わりの半端なバイトを足さない @kani(checksum_ignores_its_field) @test(sake::guests checksum::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも (像の外は拒む)
#[flux_rs::spec(fn(&[u8], usize) -> Result<u32, ImagehlpCase>)]
fn image_sum(image: &[u8], at: usize) -> Result<u32, ImagehlpCase> {
    let field = at.saturating_add(FIELD);
    let odd = at & 1 == 1;
    if odd && image.len() & 1 == 1 {
        return Err(ImagehlpCase::OddHeaderAndLength);
    }
    let before = image.get(..if odd { field.saturating_sub(1) } else { field }).ok_or(ImagehlpCase::HeaderCutShort)?;
    let mut after = image.get(field.saturating_add(4)..).ok_or(ImagehlpCase::HeaderCutShort)?;
    if odd && let Some((_, whole)) = after.split_last() {
        after = whole;
    }
    Ok(summed(summed(0, before), after))
}

/// `CheckSumMappedFile(像, 長さ, 欄の検査和の出力先, 計算した検査和の出力先)`。
///
/// # 契約
/// - 拒む: 触れられない番地は access violation の答え、測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: 長さ 0 と NULL の像は何も書かず ERROR_INVALID_PARAMETER で NULL。見出しが無ければ 0 と全ての語の和で NULL、知らない版なら 0 と 0 で NULL、他は欄の値と [`image_sum`] に長さを足したもので見出しの番地 @test(sake::guests checksum::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 一つ目の検査和を書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Imagehlp>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn check_sum_mapped_file(ctx: &mut Ctx<'_, '_, Imagehlp>, (base, length, field, sum): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "CheckSumMappedFile";
    if base == 0 || length == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    let at = ctx.at();
    let image = match abi::read_vec(ctx.process(), ctx.env(), Va::new(base), host_len(length)).or_raise(at)? {
        Ok(image) => image,
        Err(raised) => return Ok(raised),
    };
    let (stored, computed, answer) = match header(&image) {
        Header::Missing => (0, summed(0, &image).wrapping_add(length), 0),
        Header::Unknown => (0, 0, 0),
        Header::Found(place) => {
            let computed = image_sum(&image, place).map_err(|case| unsupported(API, case))?;
            let stored = word(&image, place.saturating_add(FIELD)).ok_or(unsupported(API, ImagehlpCase::HeaderCutShort))?;
            let offset = word(&image, NEW_HEADER).ok_or(unsupported(API, ImagehlpCase::HeaderCutShort))?;
            (stored, computed.wrapping_add(length), base.wrapping_add(offset))
        }
    };
    if let Err(raised) = ctx.write_or_raise(Va::new(field), &stored.to_le_bytes())? {
        return Ok(raised);
    }
    if let Err(raised) = ctx.write_or_raise(Va::new(sum), &computed.to_le_bytes())? {
        return Ok(raised);
    }
    Ok(Reply::Return(answer))
}
