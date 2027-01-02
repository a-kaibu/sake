//! 国と地域の関数 (GetUserGeoID・GetGeoInfoA・GetGeoInfoW)。
//!
//! Windows 実機 (guest/region.golden) で測った: 利用者の国は米国 (244)、地域は 39070、他の種類は -1。GetGeoInfo は米国と
//! 日本 (122) の値を持ち、番号 0 と 99999 は ERROR_INVALID_PARAMETER、種類 0 と 19 は ERROR_INVALID_FLAGS。大きさ 0 は要る
//! 大きさを返し、足りなければ ERROR_INSUFFICIENT_BUFFER (A 版は入る所まで書く)。名前の文字列は、最初に読み込んだときだけ
//! 最後のエラーを 0 にする。

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{DataLength, Number};
use sake_winapi::encoding::Encoding;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::cases::Kernel32Case;
use crate::region::RegionCase;
use crate::codepage::{CodePage, ansi};

#[cfg(test)]
mod tests;

/// 米国。
const UNITED_STATES: u32 = 244;
/// 日本。
const JAPAN: u32 = 122;
/// GEOCLASS_REGION。
const REGION_CLASS: u32 = 14;
/// GEOCLASS_NATION。
const NATION_CLASS: u32 = 16;
/// 米国の利用者の地域の番号。
const AMERICAN_REGION: u32 = 39_070;
/// 種類の上限 (GEO_ID)。
const LAST_TYPE: u32 = 18;
/// GEO_FRIENDLYNAME と GEO_OFFICIALNAME。
const LOCALIZED_NAMES: [u32; 2] = [8, 9];
/// UI の言語で変わる種類 (GEO_RFC1766・GEO_LCID・二つの名前)。
const BY_LANGUAGE: [u32; 4] = [6, 7, 8, 9];

/// 種類 1 から 18 の順の米国の値。
const AMERICA: [&str; 18] = ["244", "39.450", "-98.908", "US", "USA", "en-us", "00000409", "United States", "United States of America", "", "", "840", "23581", "1", "USD", "$", "US", "244"];
/// 種類 1 から 18 の順の日本の値。
const NIPPON: [&str; 18] = ["122", "35.156", "136.060", "JP", "JPN", "en-jp", "00000409", "Japan", "Japan", "", "", "392", "47600", "81", "JPY", "\u{A5}", "JP", "122"];

/// 国と地域の関数の借りる状態。
pub struct Located<'a> {
    /// 実行の設定の ANSI コードページ。
    pub code_page: CodePage,
    /// 国の名前の文字列を読み込んだか。
    pub named: &'a mut bool,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

fn refused(case: RegionCase) -> Halt {
    Halt::Refused(case.into())
}

/// `GetUserGeoID(種類)`。
///
/// # 契約
/// - 拒む: 測っていない種類と、日本語版の地域は扱わない場合
/// - 後: 国は UI の言語の国、米国の地域は 39070、種類 0 と 1 は -1。最後のエラーは変えない @test(the_user_lives_where_the_system_speaks) @test(sake::guests region::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn get_user_geo_id(state: Located<'_>, (class,): (Number,)) -> Result<Answer, Halt> {
    match (class.0, state.code_page) {
        (NATION_CLASS, CodePage::Western) => Ok(Answer::new(UNITED_STATES)),
        (NATION_CLASS, CodePage::Japanese) => Ok(Answer::new(JAPAN)),
        (REGION_CLASS, CodePage::Western) => Ok(Answer::new(AMERICAN_REGION)),
        (0 | 1, _) => Ok(Answer::new(u32::MAX)),
        _ => Err(refused(RegionCase::GeoClassUnmeasured)),
    }
}

/// GetGeoInfo の引数: 国の番号、種類、入れ物、大きさ、言語。
type InfoArgs = (Number, Number, Va, DataLength, Number);

fn info(mut state: Located<'_>, form: Encoding, (geo, kind, data, size, language): InfoArgs) -> Result<Answer, Halt> {
    if language.0 != 0 {
        return Err(refused(RegionCase::GeoLanguageUnmeasured));
    }
    let values = match geo.0 {
        UNITED_STATES => &AMERICA,
        JAPAN => &NIPPON,
        0 | 99_999 => return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0)),
        _ => return Err(refused(RegionCase::GeoIdUnmeasured)),
    };
    let kind = kind.0;
    if kind == 0 || kind == LAST_TYPE.saturating_add(1) {
        return Ok(Answer::fail(WinError::INVALID_FLAGS, 0));
    }
    let value = usize::try_from(kind).ok().and_then(|kind| values.get(kind.checked_sub(1)?)).ok_or_else(|| refused(RegionCase::GeoTypeUnmeasured))?;
    if state.code_page == CodePage::Japanese && BY_LANGUAGE.contains(&kind) {
        return Err(refused(RegionCase::GeoLanguageUnmeasured));
    }
    if value.is_empty() {
        return Ok(Answer::new(0));
    }
    let size = usize::try_from(size.0.cast_signed()).map_err(|_| refused(RegionCase::GeoBufferUnmeasured))?;
    if (data.get() == 0) != (size == 0) {
        return Err(refused(RegionCase::GeoBufferUnmeasured));
    }
    let units: Vec<u16> = value.encode_utf16().chain([0]).collect();
    let bytes = match form {
        Encoding::Wide => units.iter().flat_map(|unit| unit.to_le_bytes()).collect(),
        Encoding::Ansi => ansi(&units, state.code_page).ok_or_else(|| Halt::Refused(Kernel32Case::CharNotIn1252.into()))?,
    };
    let needed = u32::try_from(units.len()).map_err(|_| refused(RegionCase::GeoBufferUnmeasured))?;
    let mut answer = Answer::new(needed);
    if LOCALIZED_NAMES.contains(&kind) && !*state.named {
        *state.named = true;
        answer = Answer::fail(WinError::SUCCESS, needed);
    }
    if size == 0 {
        return Ok(answer);
    }
    if size < units.len() {
        if form == Encoding::Ansi {
            state.guest.write(data, bytes.get(..size).absent(Absent::PastEnd, bytes.as_slice()))?;
        }
        return Ok(Answer::fail(WinError::INSUFFICIENT_BUFFER, 0));
    }
    state.guest.write(data, &bytes)?;
    Ok(answer)
}

/// `GetGeoInfoW(番号, 種類, 入れ物, 大きさ, 言語)`。
///
/// # 契約
/// - 拒む: 測っていない番号・種類・言語・入れ物の組は扱わない場合。書けなければ access violation
/// - 後: 値と終わりの 0 を書いて単位の数を返す @test(a_code_is_told_in_both_widths) @test(sake::guests region::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn get_geo_info_w(state: Located<'_>, args: InfoArgs) -> Result<Answer, Halt> {
    info(state, Encoding::Wide, args)
}

/// `GetGeoInfoA(番号, 種類, 入れ物, 大きさ, 言語)`。
///
/// # 契約
/// - 拒む: [`get_geo_info_w`] と同じ
/// - 後: 値と終わりの 0 を書いてバイトの数を返す。足りなければ入る所まで書く @test(a_code_is_told_in_both_widths) @test(sake::guests region::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn get_geo_info_a(state: Located<'_>, args: InfoArgs) -> Result<Answer, Halt> {
    info(state, Encoding::Ansi, args)
}
