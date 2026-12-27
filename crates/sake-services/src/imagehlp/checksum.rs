//! imagehlp の CheckSumMappedFile (実行ファイルの検査和)。
//!
//! 全て Windows 実機 (guest/checksum.golden) で測った。検査和は、16 ビットの語の和の桁上がりを足し戻したものに、長さを足したもの。
//! - 見出し (`MZ` と `PE\0\0`) が像の中に無ければ、全ての語の和を書いて NULL を返す。見出しの後ろの版が 32 ビットでも 64 ビットでもなければ、
//!   二つの検査和を 0 にして NULL。
//! - 見出しがあれば、検査和の欄の 4 バイトを除いた和と、欄の値を書いて、見出しの番地を返す。

use sake::end::End;
use sake::guest::{Va, host_len};
use sake_imagehlp_core::checksum::{Cut, Mapped, sums};
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::DataLength;
use crate::imagehlp::cases::ImagehlpCase;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::imagehlp::Imagehlp;

/// 検査和の関数。
pub static APIS: [Api; 1] = [
    api!(Imagehlp, "CheckSumMappedFile", check_sum_mapped_file),
];

/// `CheckSumMappedFile(像, 長さ, 欄の検査和の出力先, 計算した検査和の出力先)`。
///
/// # 契約
/// - 拒む: 触れられない番地は access violation の答え、測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: 長さ 0 と NULL の像は何も書かず ERROR_INVALID_PARAMETER で NULL。見出しが無ければ 0 と全ての語の和で NULL、知らない版なら 0 と 0 で NULL、他は欄の値と [`sums`] のもので見出しの番地 @test(sake::guests checksum::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 一つ目の検査和を書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Imagehlp>, (Va, DataLength, Va, Va)) -> Result<Reply, End>)]
fn check_sum_mapped_file(ctx: &mut Ctx<'_, '_, Imagehlp>, (base, length, field, sum): (Va, DataLength, Va, Va)) -> Result<Reply, End> {
    const API: &str = "CheckSumMappedFile";
    if base.get() == 0 || length.0 == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    let image = match ctx.read_vec_or_raise(base, host_len(length.0))? {
        Ok(image) => image,
        Err(raised) => return Ok(raised),
    };
    let sums = sums(&image, Mapped { base: base.get(), length: length.0 }).map_err(|cut| {
        unsupported(API, match cut {
            Cut::HeaderCutShort => ImagehlpCase::HeaderCutShort,
            Cut::OddHeaderAndLength => ImagehlpCase::OddHeaderAndLength,
        })
    })?;
    if let Err(raised) = ctx.write_or_raise(field, &sums.stored.to_le_bytes())? {
        return Ok(raised);
    }
    if let Err(raised) = ctx.write_or_raise(sum, &sums.computed.to_le_bytes())? {
        return Ok(raised);
    }
    Ok(Reply::Return(sums.header))
}
