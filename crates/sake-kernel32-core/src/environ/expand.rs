//! 環境変数の展開 (kernel32 の `ExpandEnvironmentStringsA`)。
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
//! NULL の書き先に 0 でない大きさ、932 で変換できないバイト) は `Unsupported`。

use std::ops::Range;

use sake_core::end::Broken;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::step::Halt;

use crate::cases::Kernel32Case;
use crate::codepage::{CodePage, ansi, wide};

use super::{Environment, Text};

/// 環境 `environment` で `source` の `%名前%` を展開したバイト。
///
/// # 契約
/// - 拒む: [`substituted`] の拒む文字
/// - 後: [`substituted`] の規則でバイトの名前を引く @test(environment_names_expand_once) @test(units_expand_like_bytes)
pub fn expanded(environment: &Environment, source: &[u8], code_page: CodePage) -> Result<Result<Vec<u8>, Kernel32Case>, &'static str> {
    let text = substituted(source, |name| Ok(environment.find(&Text::from_bytes(name.to_vec(), code_page)?.units, code_page)?.map(|found| found.value.bytes)))?;
    Ok(text.map(|expanded| expanded.text))
}

/// 展開した文字。
pub struct Expanded<T> {
    /// 文字の列。
    pub text: Vec<T>,
    /// `text` のうち、変数の値を置いた範囲。
    pub values: Vec<Range<usize>>,
    /// 値の無い `%名前%` か閉じない `%` をそのまま残したか。
    pub kept: bool,
}

/// `source` (バイトか UTF-16 の単位) の `%名前%` を `value` の答えに替える。
///
/// # 契約
/// - 拒む: 値に `%` のある変数、残した `%名前%` の後にまだ `%` のある文字は `Err` の使い方
/// - 後: 値のある `%名前%` を値に替え、無い変数・空の名前・閉じない `%` はそのまま @test(environment_names_expand_once) @test(units_expand_like_bytes)
pub fn substituted<T: Copy + PartialEq + From<u8>>(source: &[T], value: impl Fn(&[T]) -> Result<Option<Vec<T>>, &'static str>) -> Result<Result<Expanded<T>, Kernel32Case>, &'static str> {
    let percent = T::from(b'%');
    let mut out = Vec::with_capacity(source.len());
    let mut rest = source;
    let mut values = Vec::new();
    let mut kept = false;
    while let Some(open) = rest.iter().position(|&unit| unit == percent) {
        let (before, after) = rest.split_at(open);
        out.extend_from_slice(before);
        let after = after.get(1..).absent_default(Absent::PastEnd);
        let Some(close) = after.iter().position(|&unit| unit == percent) else {
            // 閉じない % はそのまま。
            out.push(percent);
            out.extend_from_slice(after);
            return Ok(Ok(Expanded { text: out, values, kept: true }));
        };
        let (name, tail) = after.split_at(close);
        let tail = tail.get(1..).absent_default(Absent::PastEnd);
        let found = if name.is_empty() { None } else { value(name)? };
        if let Some(found) = found {
            if found.contains(&percent) {
                return Ok(Err(Kernel32Case::ExpandPercentInValue));
            }
            let start = out.len();
            out.extend_from_slice(&found);
            values.push(start..out.len());
        } else {
            // 残した %名前% の後の % が新しい名前の初めになるかは測っていない。
            if tail.contains(&percent) {
                return Ok(Err(Kernel32Case::ExpandAfterKeptName));
            }
            kept = true;
            out.push(percent);
            out.extend_from_slice(name);
            out.push(percent);
        }
        rest = tail;
    }
    out.extend_from_slice(rest);
    Ok(Ok(Expanded { text: out, values, kept }))
}

/// 環境 `environment` で UTF-16 の `units` の `%名前%` を展開する。
///
/// # 契約
/// - 後: ANSI のバイトにして [`expanded`] し、UTF-16 に戻す @test(units_expand_like_bytes)
///
/// # Errors
/// [`expanded`] の拒むものと、既定の ANSI コードページで変換できない文字。
pub fn expanded_units(environment: &Environment, units: &[u16], code_page: CodePage) -> Result<Vec<u16>, Halt> {
    let refused = |case: Kernel32Case| Halt::Refused(case.into());
    let source = ansi(units, code_page).ok_or_else(|| refused(Kernel32Case::ExpandUntranslatable))?;
    let text = expanded(environment, &source, code_page).map_err(|what| Halt::Broken(Broken::State(what)))?.map_err(refused)?;
    wide(&text, code_page).ok_or_else(|| refused(Kernel32Case::ExpandUntranslatable))
}

#[cfg(test)]
mod tests;
