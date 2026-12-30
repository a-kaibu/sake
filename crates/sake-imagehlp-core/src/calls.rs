//! imagehlp の関数のうち、呼んだプロセスのメモリだけを読み書きするもの。
//!
//! `CheckSumMappedFile` は全て Windows 実機 (guest/checksum.golden) で測った。検査和は、16 ビットの語の和の桁上がりを足し戻したものに、
//! 長さを足したもの。
//! - 見出し (`MZ` と `PE\0\0`) が像の中に無ければ、全ての語の和を書いて NULL を返す。見出しの後ろの版が 32 ビットでも 64 ビットでもなければ、
//!   二つの検査和を 0 にして NULL。
//! - 見出しがあれば、検査和の欄の 4 バイトを除いた和と、欄の値を書いて、見出しの番地を返す。

use sake_winapi::args::DataLength;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::cases::ImagehlpCase;
use crate::checksum::{Cut, Mapped, sums};

#[cfg(test)]
mod tests;

/// `CheckSumMappedFile(像, 長さ, 欄の検査和の出力先, 計算した検査和の出力先)`。
///
/// # 契約
/// - 拒む: 検査和の欄の前で終わる像と、奇数の番地の見出しと奇数の長さの像は `Refused`
/// - 後: 長さ 0 と NULL の像は何も書かず ERROR_INVALID_PARAMETER で NULL。見出しが無ければ 0 と全ての語の和で NULL、知らない版なら 0 と 0 で NULL、他は欄の値と [`sums`] のもので見出しの番地 @test(the_checksum_of_an_image_without_a_header_is_the_word_sum) @test(sake::guests checksum::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むものと、触れられない番地。
pub fn check_sum_mapped_file(mut guest: Guest<'_>, (base, length, field, sum): (Va, DataLength, Va, Va)) -> Result<Answer, Halt> {
    if base.get() == 0 || length.0 == 0 {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    }
    let image = guest.read_vec(base, sake_num::host_len(length.0))?;
    let sums = sums(&image, Mapped { base: base.get(), length: length.0 }).map_err(|cut| {
        Halt::Refused(match cut {
            Cut::HeaderCutShort => ImagehlpCase::HeaderCutShort,
            Cut::OddHeaderAndLength => ImagehlpCase::OddHeaderAndLength,
        }.into())
    })?;
    guest.write(field, &sums.stored.to_le_bytes())?;
    guest.write(sum, &sums.computed.to_le_bytes())?;
    Ok(Answer::new(sums.header))
}
