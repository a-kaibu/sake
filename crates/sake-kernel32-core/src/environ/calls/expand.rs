//! ANSI の環境変数の展開 (`ExpandEnvironmentStringsA`)。
//!
//! 日本語版 Windows 実機 (808、ANSI のコードページ 932、guest/expandenv.ja-golden) で測った規則:
//! - `%名前%` は書いた変数なら値に替え (名前は大文字と小文字を区別しない)、無い変数・`%%` (空の名前) はそのまま残す。
//!   閉じない `%` もそのまま残す。
//! - 展開した文字の UTF-16 の単位の数 (0 を含む) を `units`、ANSI のバイトの数 (0 を含む) を `bytes` とすると:
//!   書き先の大きさが `units` 以下なら、先頭に 0 だけを書いて `bytes + 1` を返す (大きさ 0 で NULL なら書かない)。
//!   `units` より大きく `bytes` より小さければ、先頭に 0 だけを書いて `bytes` を返す。`bytes` 以上なら全てを書いて
//!   `bytes` を返す ([`fit`])。ASCII の "abc" は大きさ 4 では収まらず 5 を返し、Shift_JIS の題 (35 バイト、17 文字) は
//!   大きさ 36 で収まる。
//! - どの場合も最後のエラーは変えない。
//!
//! 測っていない使い方 (値に `%` のある変数、残した `%名前%` の後にまだ `%` のある文字、NULL でない書き先の大きさ 0、
//! NULL の書き先に 0 でない大きさ、932 で変換できないバイト) は扱わない。

use sake_winapi::args::DataLength;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::Variables;
use super::narrow::{broken, read_text};
use crate::cases::Kernel32Case;
use crate::codepage::{CodePage, ansi, wide};
use crate::environ::expand::expanded;

/// 展開した文字の大きさと書き先の大きさから決まる答え ([`fit`])。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fit {
    /// 全てを書いて、このバイトの数 (0 を含む) を返す。
    Written(u32),
    /// UTF-16 には収まるが ANSI に収まらない: 先頭に 0 だけを書いてこの数を返す。
    AnsiShort(u32),
    /// UTF-16 に収まらない: 先頭に 0 だけを書いて (大きさ 0 なら書かない) この数を返す。
    WideShort(u32),
}

/// UTF-16 の単位の数 `units` と ANSI のバイトの数 `bytes` (どちらも 0 を含む) の展開を、大きさ `size` の書き先に書くときの答え。
///
/// # 契約
/// - 拒む: `bytes + 1` が 32 ビットを超えれば `None`
/// - 後: `size <= units` なら `WideShort(bytes + 1)`、`size < bytes` なら `AnsiShort(bytes)`、他は `Written(bytes)` @kani(expand_fit_rule) @test(sake::guests japan::expandenv::the_japanese_host_matches_windows)
pub(super) const fn fit(units: u32, bytes: u32, size: u32) -> Option<Fit> {
    if size <= units {
        return match bytes.checked_add(1) {
            Some(answer) => Some(Fit::WideShort(answer)),
            None => None,
        };
    }
    Some(if size < bytes { Fit::AnsiShort(bytes) } else { Fit::Written(bytes) })
}

/// 展開した ANSI のバイト `text` の UTF-16 の単位の数と、書き戻した ANSI のバイト (どちらも 0 を含まない)。
///
/// # 契約
/// - 拒む: 932 で変換できないバイトか、1252 の表に戻らない文字は `None`
/// - 後: 既定の ANSI コードページ `code_page` で UTF-16 にした単位の数と、それを ANSI に戻したバイト @test(sake::guests japan::expandenv::the_japanese_host_matches_windows)
fn measured(text: &[u8], code_page: CodePage) -> Option<(usize, Vec<u8>)> {
    let units = wide(text, code_page)?;
    let back = ansi(&units, code_page)?;
    Some((units.len(), back))
}

/// 扱わない使い方。
fn refused(case: Kernel32Case) -> Halt {
    Halt::Refused(case.into())
}

/// [`fit`] の通りに書いて返す。最後のエラーは変えない。
///
/// # Errors
///
/// 読み書きできないか、扱わない使い方か、内部の障害。
///
/// # 契約
/// - 後: 上の通り @test(a_string_expands_into_a_large_enough_buffer) @test(sake::guests japan::expandenv::the_japanese_host_matches_windows)
pub fn expand_environment_strings_a(mut state: Variables<'_>, (source, dest, size): (Va, Va, DataLength)) -> Result<Answer, Halt> {
    if (dest.get() == 0) != (size.0 == 0) {
        return Err(refused(Kernel32Case::ExpandUnmeasuredDestination));
    }
    let too_long = || refused(Kernel32Case::NameOrValueOver32767Chars);
    let source = read_text(&mut state, source)?.ok_or_else(too_long)?;
    let text = expanded(state.environment, &source, state.code_page).map_err(broken)?.map_err(refused)?;
    let (units, mut back) = measured(&text, state.code_page).ok_or_else(|| refused(Kernel32Case::ExpandUntranslatable))?;
    let units = u32::try_from(units).ok().and_then(|units| units.checked_add(1)).ok_or_else(too_long)?;
    let bytes = u32::try_from(back.len()).ok().and_then(|bytes| bytes.checked_add(1)).ok_or_else(too_long)?;
    let answer = match fit(units, bytes, size.0).ok_or_else(too_long)? {
        Fit::Written(answer) => {
            back.push(0);
            answer
        }
        Fit::AnsiShort(answer) | Fit::WideShort(answer) => {
            back = vec![0];
            answer
        }
    };
    if size.0 != 0 {
        state.guest.write(dest, &back)?;
    }
    Ok(Answer::new(answer))
}
