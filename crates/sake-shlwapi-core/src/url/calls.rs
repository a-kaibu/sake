//! URL の部分を取る `UrlGetPart` と、スキームを付ける `UrlApplyScheme` (A と W)。
//!
//! 規則は親の module (純な関数) にあり、Windows 実機の格子 (guest/urlgrid.h と guest/urlchars.h。英語版の CI と日本語版の 808) と
//! 全ての行で照らす。
//!
//! 測った決まり:
//! - URL・バッファ・大きさのどれかが NULL か、大きさが 0 なら E_INVALIDARG。
//! - 答えの長さと終わりの 0 が大きさに収まらなければ、要る大きさを書いて E_POINTER (バッファは変えない)。収まれば長さを書いて S_OK。
//! - UrlGetPart の空の部分は、W は S_OK、A は S_FALSE (どちらも空の列と長さ 0 を書く)。
//! - UrlApplyScheme は、付けないときは S_FALSE で何も書かない。
//! - A は既定の ANSI コードページの間を往復する (変換できない列は置き換えの文字になる)。長さはバイトの数。空の URL の A だけが、最後の
//!   エラーを ERROR_INVALID_PARAMETER にする。他は最後のエラーを変えない。

use sake_winapi::encoding::Encoding;
use sake_kernel32_core::codepage::{ansi, cp932::Invalid, widen};
use sake_winapi::args::Number;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, refuse_fault};

use super::{Part, Refusal, applied_text};
use crate::cases::ShlwapiCase;
use crate::view::Texts;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// S_OK。
const S_OK: u32 = 0;
/// S_FALSE。
const S_FALSE: u32 = 1;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// E_FAIL。
const E_FAIL: u32 = 0x8000_4005;
/// E_POINTER。
const E_POINTER: u32 = 0x8000_4003;
/// E_UNEXPECTED。
const E_UNEXPECTED: u32 = 0x8000_FFFF;
/// URL_PARTFLAG_KEEPSCHEME。
const KEEP_SCHEME: u32 = 1;

/// 出力先: バッファと、大きさの引数。
#[derive(Clone, Copy, Debug)]
struct Output {
    /// バッファ。
    buffer: Va,
    /// 大きさの引数の番地。
    size: Va,
}

/// 開いた URL。
struct Opened {
    /// 出力先の大きさ。
    room: u32,
    /// URL の単位。
    url: Vec<u16>,
    /// 空の URL の A が残す最後のエラー。
    error: Option<WinError>,
}

impl Opened {
    /// 最後のエラーを持つ答え。
    const fn answer(&self, value: u32) -> Answer {
        match self.error {
            Some(error) => Answer::fail(error, value),
            None => Answer::new(value),
        }
    }
}

/// 番号 `number` の部分。
///
/// # 契約
/// - 拒む: 0 は E_INVALIDARG、7 からは E_UNEXPECTED
/// - 後: 1 から 6 の部分 @kani(url_answers) @test(sake::guests urlgridw::the_default_host_matches_windows)
const fn part_of(number: u32) -> Result<Part, u32> {
    match number {
        0 => Err(E_INVALIDARG),
        1 => Ok(Part::Scheme),
        2 => Ok(Part::Host),
        3 => Ok(Part::User),
        4 => Ok(Part::Password),
        5 => Ok(Part::Port),
        6 => Ok(Part::Query),
        _ => Err(E_UNEXPECTED),
    }
}

/// 長さ `len` の答えを大きさ `room` に書くときの、大きさの引数に書く値と、書けるか。
///
/// # 契約
/// - 拒む: 長さに 1 を足すと 32 ビットに収まらなければ `None`
/// - 後: 終わりの 0 まで収まれば長さと真、収まらなければ要る大きさと偽 @kani(url_answers) @test(sake::guests urlgridw::the_default_host_matches_windows)
fn fitted(len: usize, room: u32) -> Option<(u32, bool)> {
    let len = u32::try_from(len).ok()?;
    let whole = len.checked_add(1)?;
    Some(if whole <= room { (len, true) } else { (whole, false) })
}

/// URL の部分 `which` の列 (`keep` なら宛先の部分の前にスキームと `:` を置く)。
///
/// # 契約
/// - 拒む: 宛先の無い URL は E_FAIL、宛先に無い部分は E_INVALIDARG
/// - 後: [`super::part`] の範囲の列。スキームは小文字。file の宛先と、スキームと問い合わせの前には何も置かない @test(sake-shlwapi-core::url::calls tests::the_url_rules_match_the_windows_grid)
fn part_text(url: &[u16], which: Part, keep: bool) -> Result<Vec<u16>, u32> {
    super::part_text(url, which, keep).map_err(|refusal| match refusal {
        Refusal::Fail => E_FAIL,
        Refusal::Absent => E_INVALIDARG,
    })
}

/// ゲストの URL を読む。
///
/// # 契約
/// - 拒む: 読めない列は `Refused`
/// - 後: 終わりの 0 の前までの単位 (A は置き換えのある変換) と、空の A の最後のエラー @test(sake::guests urlgrid::the_default_host_matches_windows) @test(sake::guests japan::urlgrid::the_japanese_host_matches_windows)
fn read_url(state: &mut Texts<'_>, family: Encoding, url: Va) -> Result<(Vec<u16>, Option<WinError>), Halt> {
    let unreadable = Halt::Refused(ShlwapiCase::UnreadableText.into());
    match family {
        Encoding::Ansi => {
            let bytes = refuse_fault(state.guest.c_string(url, usize::MAX), ShlwapiCase::UnreadableText)?.ok_or(unreadable)?;
            let error = bytes.is_empty().then_some(WinError::INVALID_PARAMETER);
            Ok((widen(&bytes, state.code_page, Invalid::Replace).ok_or(unreadable)?, error))
        }
        Encoding::Wide => {
            let units = refuse_fault(state.guest.wide_string(url, usize::MAX), ShlwapiCase::UnreadableText)?.ok_or(unreadable)?;
            Ok((units, None))
        }
    }
}

/// 答えの列 `text` と長さを出力先に書く。
///
/// # 契約
/// - 拒む: 1252 に無い文字の A と、32 ビットに収まらない長さは `Refused`。書けない出力先はアクセス違反
/// - 後: [`fitted`] の値を大きさの引数に書き、収まればバッファに終わりの 0 まで書いて `done`、収まらなければ E_POINTER @test(sake::guests urlgrid::the_default_host_matches_windows) @test(sake::guests urlgridw::the_default_host_matches_windows)
fn write_text(state: &mut Texts<'_>, family: Encoding, out: Output, opened: &Opened, text: &[u16], done: u32) -> Result<Answer, Halt> {
    let unmappable = Halt::Refused(ShlwapiCase::UnmappableText.into());
    let (len, bytes): (usize, Vec<u8>) = match family {
        Encoding::Ansi => {
            let mut bytes = ansi(text, state.code_page).ok_or(unmappable)?;
            let len = bytes.len();
            bytes.push(0);
            (len, bytes)
        }
        Encoding::Wide => (text.len(), text.iter().chain(core::iter::once(&0)).flat_map(|unit| unit.to_le_bytes()).collect()),
    };
    let (value, fits) = fitted(len, opened.room).ok_or(unmappable)?;
    if fits {
        state.guest.write(out.buffer, &bytes)?;
    }
    state.guest.write(out.size, &value.to_le_bytes())?;
    Ok(opened.answer(if fits { done } else { E_POINTER }))
}

/// 引数を確かめ、大きさの引数と URL を読む。
///
/// # 契約
/// - 拒む: NULL の引数か 0 の大きさは E_INVALIDARG の答え、読めない大きさの引数はアクセス違反。[`read_url`] の拒むもの
/// - 後: 大きさと URL @test(sake::guests urlgridw::the_default_host_matches_windows)
fn opened(state: &mut Texts<'_>, family: Encoding, url: Va, out: Output) -> Result<Result<Opened, Answer>, Halt> {
    let invalid = Answer::new(E_INVALIDARG);
    if url.get() == 0 || out.buffer.get() == 0 || out.size.get() == 0 {
        return Ok(Err(invalid));
    }
    let room = u32::from_le_bytes(state.guest.read(out.size)?);
    if room == 0 {
        return Ok(Err(invalid));
    }
    let (url, error) = read_url(state, family, url)?;
    Ok(Ok(Opened { room, url, error }))
}

/// UrlGetPart の本体。
///
/// # 契約
/// - 拒む: [`opened`] と [`write_text`] の拒むもの
/// - 後: 部分の列を書いて S_OK (A の空の部分は S_FALSE)。無い部分は何も書かずに失敗の値 @test(sake::guests urlgrid::the_default_host_matches_windows) @test(sake::guests urlgridw::the_default_host_matches_windows)
fn get_part(state: &mut Texts<'_>, family: Encoding, (url, buffer, size, which, flags): (Va, Va, Va, u32, u32)) -> Result<Answer, Halt> {
    let out = Output { buffer, size };
    let opened = match opened(state, family, url, out)? {
        Ok(opened) => opened,
        Err(answer) => return Ok(answer),
    };
    let text = match part_of(which).and_then(|which| part_text(&opened.url, which, flags & KEEP_SCHEME != 0)) {
        Ok(text) => text,
        Err(failure) => return Ok(opened.answer(failure)),
    };
    let done = if text.is_empty() && family == Encoding::Ansi { S_FALSE } else { S_OK };
    write_text(state, family, out, &opened, &text, done)
}

/// UrlApplyScheme の本体。
///
/// # 契約
/// - 拒む: [`opened`] と [`write_text`] の拒むもの
/// - 後: [`applied_text`] の列を書いて S_OK。付けないなら何も書かずに S_FALSE @test(sake::guests urlgrid::the_default_host_matches_windows) @test(sake::guests urlgridw::the_default_host_matches_windows)
fn apply_scheme(state: &mut Texts<'_>, family: Encoding, (url, buffer, size, flags): (Va, Va, Va, u32)) -> Result<Answer, Halt> {
    let out = Output { buffer, size };
    let opened = match opened(state, family, url, out)? {
        Ok(opened) => opened,
        Err(answer) => return Ok(answer),
    };
    match applied_text(&opened.url, flags) {
        Some(text) => write_text(state, family, out, &opened, &text, S_OK),
        None => Ok(opened.answer(S_FALSE)),
    }
}

/// UrlApplySchemeA。
///
/// # 契約
/// - 拒む: [`apply_scheme`] の拒むもの
/// - 後: `Encoding::Ansi` の [`apply_scheme`] @test(sake::guests urlgrid::the_default_host_matches_windows)
pub fn url_apply_scheme_a(mut state: Texts<'_>, (url, buffer, size, flags): (Va, Va, Va, Number)) -> Result<Answer, Halt> {
    apply_scheme(&mut state, Encoding::Ansi, (url, buffer, size, flags.0))
}

/// UrlApplySchemeW。
///
/// # 契約
/// - 拒む: [`apply_scheme`] の拒むもの
/// - 後: `Encoding::Wide` の [`apply_scheme`] @test(sake::guests urlgridw::the_default_host_matches_windows)
pub fn url_apply_scheme_w(mut state: Texts<'_>, (url, buffer, size, flags): (Va, Va, Va, Number)) -> Result<Answer, Halt> {
    apply_scheme(&mut state, Encoding::Wide, (url, buffer, size, flags.0))
}

/// UrlGetPartA。
///
/// # 契約
/// - 拒む: [`get_part`] の拒むもの
/// - 後: `Encoding::Ansi` の [`get_part`] @test(sake::guests urlgrid::the_default_host_matches_windows)
pub fn url_get_part_a(mut state: Texts<'_>, (url, buffer, size, which, flags): (Va, Va, Va, Number, Number)) -> Result<Answer, Halt> {
    get_part(&mut state, Encoding::Ansi, (url, buffer, size, which.0, flags.0))
}

/// UrlGetPartW。
///
/// # 契約
/// - 拒む: [`get_part`] の拒むもの
/// - 後: `Encoding::Wide` の [`get_part`] @test(sake::guests urlgridw::the_default_host_matches_windows)
pub fn url_get_part_w(mut state: Texts<'_>, (url, buffer, size, which, flags): (Va, Va, Va, Number, Number)) -> Result<Answer, Halt> {
    get_part(&mut state, Encoding::Wide, (url, buffer, size, which.0, flags.0))
}
