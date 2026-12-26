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

use sake_num::{Absent, OrAbsent as _};

use crate::end::End;
use crate::guest::Va;
use crate::run::CodePage;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::args::DataLength;
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::codepage::{ansi, wide};

use super::{Environment, Text, read_text};

#[cfg(kani)]
mod proofs;

/// 環境変数の展開の関数。
pub static APIS: [Api; 1] = [
    api!(Kernel32, "ExpandEnvironmentStringsA", expand_environment_strings_a),
];

const API: &str = "ExpandEnvironmentStringsA";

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
/// - 後: `size <= units` なら `WideShort(bytes + 1)`、`size < bytes` なら `AnsiShort(bytes)`、他は `Written(bytes)` @kani(expand_fit_rule) @test(sake::guests expandenv_matches_japanese_windows)
///
/// 篩型で絞らない: 数はどの値でも (比べるだけで、足すのは checked_add)
pub(super) const fn fit(units: u32, bytes: u32, size: u32) -> Option<Fit> {
    if size <= units {
        return match bytes.checked_add(1) {
            Some(answer) => Some(Fit::WideShort(answer)),
            None => None,
        };
    }
    Some(if size < bytes { Fit::AnsiShort(bytes) } else { Fit::Written(bytes) })
}

/// 環境 `environment` で `source` の `%名前%` を展開したバイト。
///
/// # 契約
/// - 拒む: [`substituted`] の拒む文字
/// - 後: [`substituted`] の規則でバイトの名前を引く @test(sake::guests expandenv_matches_japanese_windows) @test(environment_names_expand_once)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
pub(super) fn expanded(environment: &Environment, source: &[u8], code_page: CodePage) -> Result<Result<Vec<u8>, Kernel32Case>, End> {
    let text = substituted(source, |name| Ok(environment.find(&Text::from_bytes(name.to_vec(), code_page)?.units, code_page)?.map(|found| found.value.bytes)))?;
    Ok(text.map(|expanded| expanded.text))
}

/// 展開した文字。
pub(super) struct Expanded<T> {
    /// 文字の列。
    pub(super) text: Vec<T>,
    /// `text` のうち、変数の値を置いた範囲。
    pub(super) values: Vec<Range<usize>>,
    /// 値の無い `%名前%` か閉じない `%` をそのまま残したか。
    pub(super) kept: bool,
}

/// `source` (バイトか UTF-16 の単位) の `%名前%` を `value` の答えに替える。
///
/// # 契約
/// - 拒む: 値に `%` のある変数、残した `%名前%` の後にまだ `%` のある文字は `Err` の使い方
/// - 後: 値のある `%名前%` を値に替え、無い変数・空の名前・閉じない `%` はそのまま @test(environment_names_expand_once)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
pub(super) fn substituted<T: Copy + PartialEq + From<u8>>(source: &[T], value: impl Fn(&[T]) -> Result<Option<Vec<T>>, End>) -> Result<Result<Expanded<T>, Kernel32Case>, End> {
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

/// 環境 `environment` で UTF-16 の `units` の `%名前%` を展開する。既定の ANSI コードページで変換できない文字があれば
/// `Ok(Err)`。
pub(in crate::win) fn expanded_units(environment: &Environment, units: &[u16], code_page: CodePage) -> Result<Result<Vec<u16>, Kernel32Case>, End> {
    let Some(source) = ansi(units, code_page) else { return Ok(Err(Kernel32Case::ExpandUntranslatable)) };
    Ok(match expanded(environment, &source, code_page)? {
        Ok(text) => wide(&text, code_page).ok_or(Kernel32Case::ExpandUntranslatable),
        Err(case) => Err(case),
    })
}

/// 展開した ANSI のバイト `text` の UTF-16 の単位の数と、書き戻した ANSI のバイト (どちらも 0 を含まない)。
///
/// # 契約
/// - 拒む: 932 で変換できないバイトか、1252 の表に戻らない文字は `None`
/// - 後: 既定の ANSI コードページ `code_page` で UTF-16 にした単位の数と、それを ANSI に戻したバイト @test(sake::guests expandenv_matches_japanese_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (変換するだけ)
fn measured(text: &[u8], code_page: CodePage) -> Option<(usize, Vec<u8>)> {
    let units = wide(text, code_page)?;
    let back = ansi(&units, code_page)?;
    Some((units.len(), back))
}

/// # 契約
/// - 拒む: [`expanded`] の拒む文字、932 で変換できないバイト、NULL でない書き先の大きさ 0、NULL の書き先に 0 でない大きさ、
///   長すぎる元の文字は `Unsupported`。読めないか書けなければ access violation
/// - 後: [`fit`] の通りに書いて返す。最後のエラーは変えない @test(sake::guests expandenv_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va, DataLength)) -> Result<Reply, End>)]
fn expand_environment_strings_a(ctx: &mut Ctx<'_, '_, Kernel32>, (source, dest, size): (Va, Va, DataLength)) -> Result<Reply, End> {
    let at = ctx.at();
    if (dest.get() == 0) != (size.0 == 0) {
        return Err(unsupported(API, Kernel32Case::ExpandUnmeasuredDestination));
    }
    let source = match read_text(ctx, source.get())? {
        Ok(Some(text)) => text,
        Ok(None) => return Err(unsupported(API, Kernel32Case::NameOrValueOver32767Chars)),
        Err(reply) => return Ok(reply),
    };
    let text = expanded(&ctx.dll().environment, &source, ctx.core().code_page)?.map_err(|case| unsupported(API, case))?;
    let (units, back) = measured(&text, ctx.core().code_page).ok_or(unsupported(API, Kernel32Case::ExpandUntranslatable))?;
    let units = u32::try_from(units).ok().and_then(|units| units.checked_add(1)).ok_or(unsupported(API, Kernel32Case::NameOrValueOver32767Chars))?;
    let bytes = u32::try_from(back.len()).ok().and_then(|bytes| bytes.checked_add(1)).ok_or(unsupported(API, Kernel32Case::NameOrValueOver32767Chars))?;
    let process = ctx.process();
    let (answer, written): (u32, &[u8]) = match fit(units, bytes, size.0).ok_or(unsupported(API, Kernel32Case::NameOrValueOver32767Chars))? {
        Fit::Written(answer) => (answer, &back),
        Fit::AnsiShort(answer) | Fit::WideShort(answer) => (answer, &[]),
    };
    if size.0 != 0 && let Err(reply) = abi::write_c_string(process, ctx.env(), dest, written).or_raise(at)? {
        return Ok(reply);
    }
    Ok(Reply::Return(answer))
}

#[cfg(test)]
mod tests {
    use super::{Environment, Text, expanded};
    use crate::run::CodePage;
    use crate::win::cases::Kernel32Case;

    /// 書いた変数は一度だけ展開し (値は展開し直さない形を拒む)、無い変数・空の名前・閉じない % はそのまま残す。
    #[test]
    fn environment_names_expand_once() {
        let mut environment = Environment::default();
        let text = |bytes: &[u8]| Text::from_bytes(bytes.to_vec(), CodePage::Western).unwrap();
        for (name, value) in [("SAKEGUEST_VALUE", "xyz"), ("PCT", "1%")] {
            environment.set(text(name.as_bytes()), Some(text(value.as_bytes())), CodePage::Western).unwrap();
        }
        let cases: [(&[u8], Result<&[u8], Kernel32Case>); 6] = [
            (b"a%sakeguest_value%b", Ok(b"axyzb")),
            (b"a%NONE%b", Ok(b"a%NONE%b")),
            (b"a%%b", Ok(b"a%%b")),
            (b"a%SAKEGUEST_VALUE", Ok(b"a%SAKEGUEST_VALUE")),
            (b"%PCT%", Err(Kernel32Case::ExpandPercentInValue)),
            (b"%NONE%x%SAKEGUEST_VALUE%", Err(Kernel32Case::ExpandAfterKeptName)),
        ];
        for (text, want) in cases {
            assert_eq!(expanded(&environment, text, CodePage::Western).unwrap(), want.map(<[u8]>::to_vec), "{}", String::from_utf8_lossy(text));
        }
    }
}
