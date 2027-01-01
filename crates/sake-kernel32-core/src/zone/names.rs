//! 時差の決まりの、地域の表示の名前 (英語版と日本語版の Windows)。

use super::{FIXED_ZONES, ZONE_INFO_LEN};
use crate::codepage::CodePage;

/// 日本語版 Windows の標準の時刻と夏時間の名前 (時差は [`FIXED_ZONES`] と同じ順)。
const JAPANESE: [(i32, &str, &str); 25] = [
    (-780, "UTC+13", "UTC+13"),
    (-720, "UTC+12", "UTC+12"),
    (-660, "中央太平洋 (標準時)", "中央太平洋 (夏時間)"),
    (-600, "東オーストラリア標準時", "東オーストラリア夏時間"),
    (-570, "AUS 中央標準時", "AUS 中央夏時間"),
    (-540, "東京 (標準時)", "東京 (夏時間)"),
    (-480, "マレー半島標準時", "マレー半島夏時間"),
    (-420, "東南アジア標準時", "東南アジア夏時間"),
    (-390, "ミャンマー標準時", "ミャンマー夏時間"),
    (-345, "ネパール標準時", "ネパール夏時間"),
    (-330, "インド標準時", "インド夏時間"),
    (-300, "西アジア標準時", "西アジア夏時間"),
    (-270, "アフガニスタン標準時", "アフガニスタン夏時間"),
    (-240, "アラビア標準時", "アラビア夏時間"),
    (-180, "アラブ標準時", "アラブ夏時間"),
    (-120, "南アフリカ標準時", "南アフリカ夏時間"),
    (-60, "西中央アフリカ標準時", "西中央アフリカ夏時間"),
    (0, "協定世界時", "協定世界時"),
    (60, "カーボベルデ標準時", "カーボベルデ夏時間"),
    (120, "UTC-02", "UTC-02"),
    (180, "SA 東部標準時", "SA 東部夏時間"),
    (240, "南アメリカ西部標準時", "南アメリカ西部夏時間"),
    (300, "南アメリカ太平洋標準時", "南アメリカ太平洋夏時間"),
    (420, "米国 山地標準時", "米国 山地夏時間"),
    (600, "ハワイ標準時", "ハワイ夏時間"),
];

/// TIME_ZONE_INFORMATION の中の StandardName と DaylightName の位置。
const STANDARD_AT: usize = 4;
const DAYLIGHT_AT: usize = 88;
/// 名前の欄の大きさ (バイト)。
const NAME_BYTES: usize = 64;

/// 時差 `bias` (分) の地域の、表示の言語 `page` の標準の時刻と夏時間の名前。英語版で鍵の名前と違う地域は三つで、夏時間の
/// 名前は標準の名前の `Standard` を `Daylight` にしたもの。
///
/// # 契約
/// - 拒む: [`FIXED_ZONES`] に無い時差は `None`
/// - 後: 上の通り (英語版 Windows の GetTimeZoneInformation と日本語版 Windows の時間帯の一覧) @test(the_names_follow_the_key)
#[must_use]
pub fn zone_names(bias: i32, page: CodePage) -> Option<(String, String)> {
    let mut found = None;
    match page {
        CodePage::Japanese => {
            for (zone, standard, daylight) in JAPANESE {
                if zone == bias {
                    found = Some((standard.to_owned(), daylight.to_owned()));
                }
            }
        }
        CodePage::Western => {
            for (zone, key) in FIXED_ZONES {
                if zone == bias {
                    let standard = match key {
                        "UTC" => "Coordinated Universal Time",
                        "Singapore Standard Time" => "Malay Peninsula Standard Time",
                        "Cape Verde Standard Time" => "Cabo Verde Standard Time",
                        other => other,
                    };
                    found = Some((standard.to_owned(), standard.replace("Standard Time", "Daylight Time")));
                }
            }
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
pub fn zone_info(bias: i32, page: CodePage) -> [u8; ZONE_INFO_LEN] {
    let mut info = plain_info(bias);
    if let Some((standard, daylight)) = zone_names(bias, page) {
        for (at, name) in [(STANDARD_AT, standard), (DAYLIGHT_AT, daylight)] {
            let field = info.iter_mut().skip(at).take(NAME_BYTES);
            for (slot, byte) in field.zip(name.encode_utf16().flat_map(u16::to_le_bytes)) {
                *slot = byte;
            }
        }
    }
    info
}
