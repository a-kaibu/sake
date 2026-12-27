//! バイトの列を文字列にする `CryptBinaryToStringA`・`CryptBinaryToStringW`。
//!
//! 全て Windows 実機 (guest/cryptenc.golden) で測った。
//! - データが NULL か大きさが 0 なら、長さに触れず ERROR_INVALID_PARAMETER。知らない書式と旗も ERROR_INVALID_PARAMETER で、
//!   CRYPT_STRING_PERCENTESCAPE と十六進の書式の組は ERROR_INVALID_DATA。どちらも、入れ物が NULL なら長さを 0 にする。
//! - 入れ物が NULL なら終わりの 0 を含む長さを、書ければ含まない長さを返す。BINARY には終わりの 0 が無い。
//! - 入れ物が足りなければ ERROR_MORE_DATA。W は何も書かず (大きさ 0 なら ERROR_INVALID_PARAMETER)、A は入る所まで書く。どこで切れる
//!   かは書式の部分ごとに決まる ([`crate::encode::Pieces`])。長さは入れ物の大きさのままで、Base64 の字が全て入っていれば要る長さ。
//! - CRYPT_STRING_HASHDATA は、データの代わりにその SHA-1 を書く。
//! - CRYPT_STRING_PERCENTESCAPE は BASE64 と見出しの書式の `+`・`/`・`=` を `%2B`・`%2F`・`%3D` にし、BASE64_ANY などでは何も変えない。

use sake_kernel32_core::codepage;
use sake_winapi::args::{DataLength, Flags};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};
use sha1::{Digest, Sha1};

use super::memory::{put_length, read, word};
use super::{CryptStringCase, Encoding, Strings, case};
use crate::encode::{self, Refused};
use crate::{HASH_DATA, PERCENT_ESCAPE};

const FALSE: u32 = 0;
const TRUE: u32 = 1;

/// 関数の引数: データ、大きさ、旗、入れ物、長さ。
pub type ToStringArgs = (Va, DataLength, Flags, Va, Va);

/// 長さ `count` を `length` へ書き、`error` があれば FALSE とそのエラー、無ければ TRUE。
fn answer(state: &mut Strings<'_>, length: Va, count: usize, error: Option<WinError>) -> Result<Answer, Halt> {
    put_length(&mut state.guest, length, count)?;
    Ok(match error {
        Some(error) => Answer::fail(error, FALSE),
        None => Answer::new(TRUE),
    })
}

/// CryptBinaryToString の A と W。
///
/// # 契約
/// - 拒む: W で、コードページの文字にならないバイトを文字にするなら `Refused`
/// - 後: 規則はこのファイルの先頭。データ・長さ・入れ物に触れられなければ access violation @test(base64_round_trips) @test(sake::guests cryptenc::the_default_host_matches_windows)
fn binary_to_string(mut state: Strings<'_>, (data, size, flags, text, length): ToStringArgs, encoding: Encoding) -> Result<Answer, Halt> {
    if data.get() == 0 || size.0 == 0 {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
    }
    let style = match encode::style(flags.0) {
        Ok(style) => style,
        Err(refused) => {
            let error = match refused {
                Refused::Parameter => WinError::INVALID_PARAMETER,
                Refused::Data => WinError::INVALID_DATA,
            };
            if text.get() == 0 {
                state.guest.write(length, &[0; 4])?;
            }
            return Ok(Answer::fail(error, FALSE));
        }
    };
    let bytes = read(&mut state.guest, data, sake_num::host_len(size.0))?;
    let made = if flags.0 & HASH_DATA == 0 { encode::pieces(&bytes, style) } else { encode::pieces(&Sha1::digest(&bytes), style) };
    let binary = style.is_binary();
    let needed = made.needed(style);
    if text.get() == 0 {
        return answer(&mut state, length, needed, None);
    }
    let capacity = sake_num::host_len(word(&mut state.guest, length)?);
    if capacity < needed {
        return match encoding {
            Encoding::Wide if capacity == 0 => Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE)),
            Encoding::Wide => answer(&mut state, length, made.short(capacity).1, Some(WinError::MORE_DATA)),
            Encoding::Ansi => {
                let (bytes, count) = made.short(capacity);
                state.guest.write(text, &bytes)?;
                answer(&mut state, length, count, Some(WinError::MORE_DATA))
            }
        };
    }
    let mut out = made.into_text();
    let count = out.len();
    if !binary {
        out.push(0);
    }
    // 旗の無い W の BINARY は、データのバイトをそのまま写す。
    if encoding == Encoding::Wide && !(binary && flags.0 & (HASH_DATA | PERCENT_ESCAPE) == 0) {
        let units = codepage::wide(&out, state.code_page).ok_or_else(|| case(CryptStringCase::BytesOutsideCodePage))?;
        out = units.iter().flat_map(|unit| unit.to_le_bytes()).collect();
    }
    state.guest.write(text, &out)?;
    answer(&mut state, length, count, None)
}

/// `CryptBinaryToStringA`。
pub fn binary_to_string_a(state: Strings<'_>, args: ToStringArgs) -> Result<Answer, Halt> {
    binary_to_string(state, args, Encoding::Ansi)
}

/// `CryptBinaryToStringW`。
pub fn binary_to_string_w(state: Strings<'_>, args: ToStringArgs) -> Result<Answer, Halt> {
    binary_to_string(state, args, Encoding::Wide)
}
