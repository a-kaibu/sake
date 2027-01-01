//! shlwapi の道筋をつなぐ関数 (PathCanonicalize・PathCombine・PathAppend)。
//!
//! 規則は [`super::super::join`] の純な関数にあり、ここはゲストの文字列を読み、規則が書いた単位を出力の先へ書く。測ったのは
//! guest/pathjoin.h と guest/pathpfx.h の格子。

use sake_winapi::encoding::Encoding;
use core::marker::PhantomData;

use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer as Reply, Halt, Step};

use super::{Pending, Walked, bytes_of, finish, form_of, read_units, walking};
use crate::find::calls::Prepare;
use crate::path::{self as rules, Buffer};
use crate::view::Texts;

#[cfg(test)]
mod tests;

/// FALSE。
const FALSE: u32 = 0;

/// A と W の一方。
pub trait Width {
    /// 引数の文字列の族。
    const FAMILY: Encoding;
    /// PathCanonicalize の名前。
    const CANONICALIZE: &'static str;
    /// PathCombine の名前。
    const COMBINE: &'static str;
    /// PathAppend の名前。
    const APPEND: &'static str;
}

/// A の関数。
pub struct Narrow;
/// W の関数。
pub struct Wide;

impl Width for Narrow {
    const FAMILY: Encoding = Encoding::Ansi;
    const CANONICALIZE: &'static str = "PathCanonicalizeA";
    const COMBINE: &'static str = "PathCombineA";
    const APPEND: &'static str = "PathAppendA";
}

impl Width for Wide {
    const FAMILY: Encoding = Encoding::Wide;
    const CANONICALIZE: &'static str = "PathCanonicalizeW";
    const COMBINE: &'static str = "PathCombineW";
    const APPEND: &'static str = "PathAppendW";
}

/// 出力の先 `to` の初めから、規則が書いた単位を全て書くもの。
fn all(family: Encoding, to: Va, out: &Buffer, value: u32, error: Option<WinError>) -> Pending {
    Pending { to: to.get(), bytes: bytes_of(family, out.units()), value, error }
}

/// 文字列 `at` を読む (NULL は空の文字列)。
fn read_or_empty(state: &mut Texts<'_>, family: Encoding, at: Va) -> Result<Vec<u16>, Halt> {
    if at.get() == 0 { Ok(Vec::new()) } else { read_units(state, family, at) }
}

/// `PathCanonicalize(出力, 道筋)`。
///
/// # 契約
/// - 拒む: 読めない・書けない文字列は `Refused`
/// - 後: 出力か道筋が NULL なら ERROR_INVALID_PARAMETER で FALSE (出力があれば空の文字列にする)。他は [`rules::canonicalize`] の書いた単位を書き、畳めれば TRUE、畳めなければ ERROR_FILENAME_EXCED_RANGE で FALSE @test(sake-shlwapi-core::path::calls::join tests::dots_are_folded_into_the_output) @test(sake::guests pathjoin::the_default_host_matches_windows) @test(sake::guests pathjoinw::the_default_host_matches_windows)
pub struct Canonicalize<W>(PhantomData<W>);

impl<W: Width> Walked for Canonicalize<W> {
    type Args = (Va, Va);

    fn begin(mut state: Texts<'_>, (to, path): (Va, Va)) -> Result<Step<Prepare, Pending>, Halt> {
        let family = W::FAMILY;
        if to.get() == 0 || path.get() == 0 {
            let pending = if to.get() == 0 {
                Pending { to: 0, bytes: Vec::new(), value: FALSE, error: Some(WinError::INVALID_PARAMETER) }
            } else {
                all(family, to, &Buffer::new(&[]), FALSE, Some(WinError::INVALID_PARAMETER))
            };
            return Ok(Step::Done(finish(&mut state, pending, None)?));
        }
        let text = read_units(&mut state, family, path)?;
        let mut out = Buffer::blank();
        let done = rules::canonicalize(form_of(state.code_page, family), &text, &mut out);
        let error = (!done).then_some(WinError::FILENAME_EXCED_RANGE);
        walking(state, W::CANONICALIZE, family, !text.is_empty(), all(family, to, &out, u32::from(done), error))
    }
}

/// `PathCombine(出力, 左, 右)`。
///
/// # 契約
/// - 拒む: 読めない・書けない文字列は `Refused`
/// - 後: 出力が NULL なら NULL。両方の道筋が NULL なら出力を空にして NULL。片方だけの NULL は空の文字列と同じ。他は [`rules::combine`] の書いた単位を書き、つなげれば出力の番地、つなげなければ NULL。初めの呼び出しの他は最後のエラーを変えない @test(sake-shlwapi-core::path::calls::join tests::dots_are_folded_into_the_output) @test(sake::guests pathjoin::the_default_host_matches_windows) @test(sake::guests pathjoinw::the_default_host_matches_windows)
pub struct Combine<W>(PhantomData<W>);

impl<W: Width> Walked for Combine<W> {
    type Args = (Va, Va, Va);

    fn begin(mut state: Texts<'_>, (to, left, right): (Va, Va, Va)) -> Result<Step<Prepare, Pending>, Halt> {
        let family = W::FAMILY;
        if to.get() == 0 {
            return Ok(Step::Done(Reply::new(0)));
        }
        if left.get() == 0 && right.get() == 0 {
            let pending = all(family, to, &Buffer::new(&[]), 0, None);
            return Ok(Step::Done(finish(&mut state, pending, None)?));
        }
        let [left, right] = [read_or_empty(&mut state, family, left)?, read_or_empty(&mut state, family, right)?];
        let mut out = Buffer::blank();
        let done = rules::combine(form_of(state.code_page, family), &left, &right, &mut out);
        let walked = !(left.is_empty() && right.is_empty());
        walking(state, W::COMBINE, family, walked, all(family, to, &out, if done { to.get() } else { 0 }, None))
    }
}

/// `PathAppend(道筋, 足すもの)`。
///
/// # 契約
/// - 拒む: 読めない・書けない文字列は `Refused`
/// - 後: どちらかが NULL なら何もせずに FALSE。他は [`rules::append`] の書いた単位を道筋に書き、つなげれば TRUE、つなげなければ FALSE。初めの呼び出しの他は最後のエラーを変えない @test(sake-shlwapi-core::path::calls::join tests::dots_are_folded_into_the_output) @test(sake::guests pathjoin::the_default_host_matches_windows) @test(sake::guests pathjoinw::the_default_host_matches_windows)
pub struct Append<W>(PhantomData<W>);

impl<W: Width> Walked for Append<W> {
    type Args = (Va, Va);

    fn begin(mut state: Texts<'_>, (path, more): (Va, Va)) -> Result<Step<Prepare, Pending>, Halt> {
        let family = W::FAMILY;
        if path.get() == 0 || more.get() == 0 {
            return Ok(Step::Done(Reply::new(FALSE)));
        }
        let [left, right] = [read_units(&mut state, family, path)?, read_units(&mut state, family, more)?];
        let mut out = Buffer::new(&left);
        let done = rules::append(form_of(state.code_page, family), &left, &right, &mut out);
        let walked = !(left.is_empty() && right.is_empty());
        walking(state, W::APPEND, family, walked, all(family, path, &out, u32::from(done), None))
    }
}
