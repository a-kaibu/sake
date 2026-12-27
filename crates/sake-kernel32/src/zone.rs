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

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use sake::win::args::Number;
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;

use sake::win::kernel32::Kernel32;
use sake::win::kernel32::clock::{TIME_ZONE_ID_UNKNOWN, get_system_time_as_file_time};
use sake_kernel32_core::clock::calendar;
use sake_kernel32_core::zone::{DYNAMIC_LEN, Way, ZONE_INFO_LEN, Zone, cut_at, dynamic_info, key_name, named_bias, plain_info};

/// 時差の決まりの関数。
pub static APIS: [Api; 5] = [
    api!(Kernel32, "GetDynamicTimeZoneInformation", get_dynamic_time_zone_information),
    api!(Kernel32, "GetSystemTimePreciseAsFileTime", get_system_time_as_file_time),
    api!(Kernel32, "GetTimeZoneInformationForYear", get_time_zone_information_for_year),
    api!(Kernel32, "SystemTimeToTzSpecificLocalTime", portable system_time_to_tz_specific_local_time),
    api!(Kernel32, "TzSpecificLocalTimeToSystemTime", tz_specific_local_time_to_system_time),
];


/// 二つの変換の手順。`zone` は決まりの番地 (NULL なら今の地方時)、`from` と `to` は SYSTEMTIME の番地。
///
/// # 契約
/// - 拒む: ゲストのメモリを読み書きできなければアクセス違反の返事 (時刻を決まりより先に読む。guest/rawptrk.golden の zone_and_from)
/// - 後: 冒頭の規則で変えた時刻を `to` に書いて TRUE。初めての成功は最後のエラーを 0 にし、後は変えない。誤った時刻・切り替え・表せない答えは出力に触れず ERROR_INVALID_PARAMETER で FALSE @test(sake::guests zones::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Way, (Va, Va, Va)) -> Result<Reply, End>)]
fn convert(ctx: &mut Ctx<'_, '_, Kernel32>, way: Way, (zone, from, to): (Va, Va, Va)) -> Result<Reply, End> {
    let fields = match ctx.read_or_raise::<[u8; 16]>(from)? {
        Ok(bytes) => cut_at(bytes.as_chunks::<4>().0, 0),
        Err(reply) => return Ok(reply),
    };
    let zone = if zone.get() == 0 {
        Zone::fixed(ctx.env().host.wall().bias)
    } else {
        match ctx.read_or_raise::<[u8; ZONE_INFO_LEN]>(zone)? {
            Ok(bytes) => Zone::of(&bytes),
            Err(reply) => return Ok(reply),
        }
    };
    let Some(ticks) = zone.converted(way, &fields) else {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    };
    if let Err(reply) = ctx.write_or_raise(to, &calendar(ticks))? {
        return Ok(reply);
    }
    if !ctx.dll().zones_used {
        ctx.dll_mut().zones_used = true;
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(Reply::Return(TRUE))
}

/// `SystemTimeToTzSpecificLocalTime(決まり, 世界時, 地方時の出力)`。
///
/// # 契約
/// - 拒む: [`convert`] の拒むもの
/// - 後: 地方時への [`convert`] の答え @test(sake::guests zones::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va, Va)) -> Result<Reply, End>)]
fn system_time_to_tz_specific_local_time(ctx: &mut Ctx<'_, '_, Kernel32>, args: (Va, Va, Va)) -> Result<Reply, End> {
    convert(ctx, Way::ToLocal, args)
}

/// `TzSpecificLocalTimeToSystemTime(決まり, 地方時, 世界時の出力)`。
///
/// # 契約
/// - 拒む: [`convert`] の拒むもの
/// - 後: 世界時への [`convert`] の答え @test(sake::guests zones::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va, Va)) -> Result<Reply, End>)]
fn tz_specific_local_time_to_system_time(ctx: &mut Ctx<'_, '_, Kernel32>, args: (Va, Va, Va)) -> Result<Reply, End> {
    convert(ctx, Way::ToUtc, args)
}

/// `GetDynamicTimeZoneInformation(出力)`。
///
/// # 契約
/// - 拒む: 書けなければアクセス違反の返事
/// - 後: ホストの時差の決まりと、[`FIXED_ZONES`] の鍵の名前 (表に無い時差は、SetTimeZoneInformation で置いた独自の時差と同じ空の名前) と、夏時間を使わない旗 (名前が空のときだけ 1) を書いて TIME_ZONE_ID_UNKNOWN。最後のエラーは変えない @test(sake::guests zones::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va,)) -> Result<Reply, End>)]
fn get_dynamic_time_zone_information(ctx: &mut Ctx<'_, '_, Kernel32>, (out,): (Va,)) -> Result<Reply, End> {
    let bias = ctx.env().host.wall().bias;
    let info = dynamic_info(bias);
    Ok(Reply::after(ctx.write_or_raise(out, &info)?, Reply::Return(TIME_ZONE_ID_UNKNOWN)))
}

/// `GetTimeZoneInformationForYear(年, 地域, 出力)`。
///
/// # 契約
/// - 拒む: [`FIXED_ZONES`] に無い、空でない鍵の名前は `Unsupported`。読み書きできなければアクセス違反の返事
/// - 後: NULL の地域はホストの時差、鍵の名前の地域はその時差の決まりを書いて TRUE (夏時間の無い地域なので年によらない。前に渡した地域と違えば読み直し、最後のエラーを 0 にする)。空の鍵の名前は出力に触れず ERROR_FILE_NOT_FOUND で FALSE @test(sake::guests zones::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Number, Va, Va)) -> Result<Reply, End>)]
fn get_time_zone_information_for_year(ctx: &mut Ctx<'_, '_, Kernel32>, (_year, zone, out): (Number, Va, Va)) -> Result<Reply, End> {
    let bias = if zone.get() == 0 {
        ctx.env().host.wall().bias
    } else {
        let bytes = match ctx.read_or_raise::<[u8; DYNAMIC_LEN]>(zone)? {
            Ok(bytes) => bytes,
            Err(reply) => return Ok(reply),
        };
        let key = key_name(&bytes);
        if key.is_empty() {
            return ctx.fail(WinError::FILE_NOT_FOUND, FALSE);
        }
        let (bias, known) = named_bias(&key).ok_or_else(|| unsupported("GetTimeZoneInformationForYear", Kernel32Case::UnnamedTimeZone))?;
        if ctx.dll().last_zone.as_deref() != Some(known) {
            ctx.dll_mut().last_zone = Some(known.to_owned());
            ctx.set_last_error(WinError::SUCCESS)?;
        }
        bias
    };
    Ok(Reply::after(ctx.write_or_raise(out, &plain_info(bias))?, Reply::Return(TRUE)))
}
