//! IDirectInputDevice::GetCapabilities の DIDEVCAPS。値は CI の Windows (windows-2025) のキーボードとマウス (guest/dinputcaps.golden)。

use super::custom::Kind;

/// DIDEVCAPS の大きさ (DirectInput 5 からの形)。他の dwSize は E_INVALIDARG。
pub const FULL: u32 = 0x2C;
/// DIDEVCAPS の古い形の大きさ。
pub const SHORT: u32 = 0x18;

/// DIDC_ATTACHED | DIDC_EMULATED。
const FLAGS: u32 = 5;

/// dwSize が `size` の DIDEVCAPS の、dwSize に続く語 (dwFlags・dwDevType・dwAxes・dwButtons・dwPOVs と、長い形の残り)。
/// `classic` は dinput.dll の装置 (dwDevType の番号が DirectInput 8 と違う)。
///
/// # 契約
/// - 拒む: [`FULL`] と [`SHORT`] の他の大きさは `None`
/// - 後: 語の数は `size / 4 - 1` @test(every_caps_fills_its_size)
///
/// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
#[must_use]
pub const fn words(kind: Kind, classic: bool, size: u32) -> Option<[u32; 10]> {
    if size != FULL && size != SHORT {
        return None;
    }
    let (axes, buttons) = match kind {
        Kind::Keyboard => (0, 128),
        Kind::Mouse => (3, 5),
    };
    let kind_of = device_type(kind, classic);
    Some([FLAGS, kind_of, axes, buttons, 0, 0, 0, 0, 0, 0])
}

/// 装置の dwDevType。`classic` は dinput.dll の番号。
///
/// # 契約
/// - 後: キーボードは 0x413 (dinput.dll は 0x403)、マウスは 0x112 (0x102) @test(sake::guests dinputobjects::the_default_host_matches_windows)
///
/// 篩型で絞らない: 列挙だけ
#[must_use]
pub(super) const fn device_type(kind: Kind, classic: bool) -> u32 {
    match (kind, classic) {
        (Kind::Keyboard, true) => 0x403,
        (Kind::Keyboard, false) => 0x413,
        (Kind::Mouse, true) => 0x102,
        (Kind::Mouse, false) => 0x112,
    }
}

/// [`words`] のうち `size` の形が持つ語の数。
///
/// # 契約
/// - 後: `size / 4 - 1` @test(every_caps_fills_its_size)
///
/// 篩型で絞らない: 大きさはどの値でも (割るだけ)
#[must_use]
pub const fn count(size: u32) -> usize {
    if size == FULL { 10 } else { 5 }
}

#[cfg(test)]
mod tests {
    use super::{FULL, SHORT, Kind, count, words};

    #[test]
    fn every_caps_fills_its_size() {
        for kind in [Kind::Keyboard, Kind::Mouse] {
            for classic in [false, true] {
                assert!(words(kind, classic, FULL).is_some());
                assert_eq!(words(kind, classic, 0x20), None);
            }
        }
        assert_eq!(u32::try_from(count(SHORT)).ok(), Some(SHORT / 4 - 1));
        assert_eq!(u32::try_from(count(FULL)).ok(), Some(FULL / 4 - 1));
    }
}
