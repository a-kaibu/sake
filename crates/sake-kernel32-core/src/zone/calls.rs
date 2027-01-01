//! 時差の決まりを渡した、世界時と地方時の間の変換 (kernel32 の `SystemTimeToTzSpecificLocalTime`・`TzSpecificLocalTimeToSystemTime`・
//! `GetTimeZoneInformationForYear`・`GetDynamicTimeZoneInformation`) と `GetSystemTimePreciseAsFileTime`。
//!
//! Windows 実機 (guest/zones.golden) で測った:
//! - 夏時間は、標準の時刻と夏の時刻へ切り替える月が両方 0 でないときだけある。無ければ時差は Bias だけで、標準のずれも足さない。
//! - 切り替えの日は、年が 0 なら月の第何の曜日 (5 は最後)、0 でなければその日付だけ (他の年でもその日付と比べる)。
//! - 世界時から変えるときの年は Bias だけで変えた地方時の年で、切り替えは世界時で比べる。地方時から変えるときの年は渡した年で、
//!   切り替えは地方時で比べるので、無い時刻は夏時間、二度ある時刻は夏時間の時刻になる。
//! - 時差は秒の数を 32 ビットで回して数える。表せない切り替えか答えは ERROR_INVALID_PARAMETER で、出力に触れない。
//! - 変換の初めての成功は最後のエラーを 0 にし、その後の成功は変えない。

#[cfg(test)]
mod tests;

use sake_winapi::args::Number;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{DYNAMIC_LEN, Way, ZONE_INFO_LEN, Zone, cut_at, dynamic_info, key_name, named_bias, zone_info};
use crate::cases::Kernel32Case;
use crate::clock::calendar;
use crate::clock::calls::TIME_ZONE_ID_UNKNOWN;
use crate::codepage::CodePage;

const TRUE: u32 = 1;
const FALSE: u32 = 0;

/// タイム ゾーンの関数の触る所。
pub trait Zoned {
    /// 呼んだプログラムのメモリ。
    fn guest(&mut self) -> Guest<'_>;
    /// ホストの協定世界時との差 (分)。
    fn bias(&mut self) -> i32;
    /// 表示の言語 (ANSI コードページ)。
    fn page(&self) -> CodePage;
    /// このプロセスがタイム ゾーンの変換をしたことがあるか。
    fn zones_used(&mut self) -> &mut bool;
    /// 最後に名前で引いたタイム ゾーンの名前。
    fn last_zone(&mut self) -> &mut Option<String>;
}

/// 二つの変換の手順。`zone` は決まりの番地 (NULL なら今の地方時)、`from` と `to` は SYSTEMTIME の番地。
///
/// # 契約
/// - 拒む: ゲストのメモリを読み書きできなければアクセス違反の返事 (時刻を決まりより先に読む。guest/rawptrk.golden の zone_and_from)
/// - 後: 冒頭の規則で変えた時刻を `to` に書いて TRUE。初めての成功は最後のエラーを 0 にし、後は変えない。誤った時刻・切り替え・表せない答えは出力に触れず ERROR_INVALID_PARAMETER で FALSE @test(sake::guests zones::the_default_host_matches_windows)
fn convert(state: &mut dyn Zoned, way: Way, (zone, from, to): (Va, Va, Va)) -> Result<Answer, Halt> {
    let fields = cut_at(state.guest().read::<16>(from)?.as_chunks::<4>().0, 0);
    let zone = if zone.get() == 0 {
        Zone::fixed(state.bias())
    } else {
        Zone::of(&state.guest().read::<ZONE_INFO_LEN>(zone)?)
    };
    let Some(ticks) = zone.converted(way, &fields) else {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
    };
    state.guest().write(to, &calendar(ticks))?;
    if core::mem::replace(state.zones_used(), true) {
        Ok(Answer::new(TRUE))
    } else {
        Ok(Answer::fail(WinError::SUCCESS, TRUE))
    }
}

/// `SystemTimeToTzSpecificLocalTime(決まり, 世界時, 地方時の出力)`。
///
/// # 契約
/// - 拒む: [`convert`] の拒むもの
/// - 後: 地方時への [`convert`] の答え @test(sake::guests zones::the_default_host_matches_windows)
///
/// # Errors
/// 触れられないメモリ、名前の分からないタイム ゾーン。
pub fn system_time_to_tz_specific_local_time(state: &mut dyn Zoned, args: (Va, Va, Va)) -> Result<Answer, Halt> {
    convert(state, Way::ToLocal, args)
}

/// `TzSpecificLocalTimeToSystemTime(決まり, 地方時, 世界時の出力)`。
///
/// # 契約
/// - 拒む: [`convert`] の拒むもの
/// - 後: 世界時への [`convert`] の答え @test(sake::guests zones::the_default_host_matches_windows)
///
/// # Errors
/// 触れられないメモリ、名前の分からないタイム ゾーン。
pub fn tz_specific_local_time_to_system_time(state: &mut dyn Zoned, args: (Va, Va, Va)) -> Result<Answer, Halt> {
    convert(state, Way::ToUtc, args)
}

/// `GetDynamicTimeZoneInformation(出力)`。
///
/// # 契約
/// - 拒む: 書けなければアクセス違反の返事
/// - 後: ホストの時差の決まりと、[`FIXED_ZONES`] の鍵の名前 (表に無い時差は、SetTimeZoneInformation で置いた独自の時差と同じ空の名前) と、夏時間を使わない旗 (名前が空のときだけ 1) を書いて TIME_ZONE_ID_UNKNOWN。最後のエラーは変えない @test(sake::guests zones::the_default_host_matches_windows)
///
/// # Errors
/// 触れられないメモリ、名前の分からないタイム ゾーン。
pub fn get_dynamic_time_zone_information(state: &mut dyn Zoned, (out,): (Va,)) -> Result<Answer, Halt> {
    let bias = state.bias();
    let info = dynamic_info(bias, state.page());
    state.guest().write(out, &info)?;
    Ok(Answer::new(TIME_ZONE_ID_UNKNOWN))
}

/// `GetTimeZoneInformationForYear(年, 地域, 出力)`。
///
/// # 契約
/// - 拒む: [`FIXED_ZONES`] に無い、空でない鍵の名前は `Unsupported`。読み書きできなければアクセス違反の返事
/// - 後: NULL の地域はホストの時差、鍵の名前の地域はその時差の決まりを書いて TRUE (夏時間の無い地域なので年によらない。前に渡した地域と違えば読み直し、最後のエラーを 0 にする)。空の鍵の名前は出力に触れず ERROR_FILE_NOT_FOUND で FALSE @test(sake::guests zones::the_default_host_matches_windows)
///
/// # Errors
/// 触れられないメモリ、名前の分からないタイム ゾーン。
pub fn get_time_zone_information_for_year(state: &mut dyn Zoned, (_year, zone, out): (Number, Va, Va)) -> Result<Answer, Halt> {
    let mut first = false;
    let bias = if zone.get() == 0 {
        state.bias()
    } else {
        let bytes = state.guest().read::<DYNAMIC_LEN>(zone)?;
        let key = key_name(&bytes);
        if key.is_empty() {
            return Ok(Answer::fail(WinError::FILE_NOT_FOUND, FALSE));
        }
        let (bias, known) = named_bias(&key).ok_or(Halt::Refused(Kernel32Case::UnnamedTimeZone.into()))?;
        if state.last_zone().as_deref() != Some(known) {
            *state.last_zone() = Some(known.to_owned());
            first = true;
        }
        bias
    };
    let info = zone_info(bias, state.page());
    state.guest().write(out, &info)?;
    Ok(if first { Answer::fail(WinError::SUCCESS, TRUE) } else { Answer::new(TRUE) })
}
