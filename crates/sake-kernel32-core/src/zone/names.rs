//! 時差の決まりの、地域の表示の名前 (英語版 Windows)。

use super::{FIXED_ZONES, ZONE_INFO_LEN};

/// TIME_ZONE_INFORMATION の中の StandardName と DaylightName の位置。
const STANDARD_AT: usize = 4;
const DAYLIGHT_AT: usize = 88;
/// 名前の欄の大きさ (バイト)。
const NAME_BYTES: usize = 64;

/// 時差 `bias` (分) の地域の標準の時刻と夏時間の名前。表示の名前が鍵の名前と違う地域は三つで、夏時間の名前は標準の名前の
/// `Standard` を `Daylight` にしたもの。
///
/// # 契約
/// - 拒む: [`FIXED_ZONES`] に無い時差は `None`
/// - 後: 上の通り (英語版 Windows の GetTimeZoneInformation) @test(the_names_follow_the_key)
#[must_use]
pub fn zone_names(bias: i32) -> Option<(&'static str, String)> {
    let mut found = None;
    for (zone, key) in FIXED_ZONES {
        if zone == bias {
            let standard = match key {
                "UTC" => "Coordinated Universal Time",
                "Singapore Standard Time" => "Malay Peninsula Standard Time",
                "Cape Verde Standard Time" => "Cabo Verde Standard Time",
                other => other,
            };
            found = Some((standard, standard.replace("Standard Time", "Daylight Time")));
        }
    }
    found
}

/// Bias だけの TIME_ZONE_INFORMATION。
///
/// # 契約
/// - 後: 始めの 4 バイトが `bias`、他は 0 @kani(zone_fields_are_read_in_place)
#[must_use]
pub fn plain_info(bias: i32) -> [u8; ZONE_INFO_LEN] {
    let mut info = [0_u8; ZONE_INFO_LEN];
    for (slot, byte) in info.iter_mut().zip(bias.to_le_bytes()) {
        *slot = byte;
    }
    info
}

/// GetTimeZoneInformation が書く、時差 `bias` の夏時間の無い決まり: Bias と名前 (表に無い時差では空)。
///
/// # 契約
/// - 後: 上の通りで、切り替えと他のずれは 0 @test(the_names_follow_the_key) @test(sake::guests crtstrf::the_default_host_matches_windows)
#[must_use]
pub fn zone_info(bias: i32) -> [u8; ZONE_INFO_LEN] {
    let mut info = plain_info(bias);
    if let Some((standard, daylight)) = zone_names(bias) {
        for (at, name) in [(STANDARD_AT, standard), (DAYLIGHT_AT, daylight.as_str())] {
            let field = info.iter_mut().skip(at).take(NAME_BYTES);
            for (slot, byte) in field.zip(name.encode_utf16().flat_map(u16::to_le_bytes)) {
                *slot = byte;
            }
        }
    }
    info
}
