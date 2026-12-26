//! 時差の決まりの読み方と、切り替えの日と、夏時間の期間の証明。Windows 実機との照合は guest/zones.c の縦断試験。

use super::{CutDay, Summer, Way, ZONE_INFO_LEN, Zone, cut_day, in_summer, plain_info, shifted, ticks_of};
use crate::clock::LARGEST;

/// 名前の欄を読まずに、決まった位置の時差と切り替えの欄を読む。書いた時差だけの情報は、その時差の決まりに戻る。
#[kani::proof]
#[kani::unwind(12)]
fn zone_fields_are_read_in_place() {
    let bytes: [u8; ZONE_INFO_LEN] = kani::any();
    let zone = Zone::of(&bytes);
    let word = |at: usize| i32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
    let field = |at: usize| u64::from(u16::from_le_bytes([bytes[at], bytes[at + 1]]));
    assert!(zone.bias == word(0) && zone.standard.1 == word(84) && zone.daylight.1 == word(168));
    let index: usize = kani::any();
    kani::assume(index < 8);
    assert!(zone.standard.0[index] == field(68 + 2 * index));
    assert!(zone.daylight.0[index] == field(152 + 2 * index));
    let bias: i32 = kani::any();
    let info = plain_info(bias);
    assert!(i32::from_le_bytes([info[0], info[1], info[2], info[3]]) == bias);
    let at: usize = kani::any();
    kani::assume(at >= 4 && at < ZONE_INFO_LEN);
    assert!(info[at] == 0);
}

/// 夏時間は、北半球では夏の切り替えから標準の切り替えの前まで、南半球では標準の切り替えから夏の切り替えの前までの外。
#[kani::proof]
#[kani::unwind(1)]
fn summer_lies_between_the_cuts() {
    let (standard, daylight, at): (i64, i64, i64) = kani::any();
    let summer = in_summer(Summer { standard, daylight }, at);
    if daylight < standard {
        assert!(summer == (at >= daylight && at < standard));
    } else {
        assert!(summer != (at >= standard && at < daylight));
    }
}

/// 動かした時刻は範囲の中で、同じ時差で逆に動かすと元の時刻に戻る。
#[kani::proof]
#[kani::unwind(1)]
fn shifts_undo_each_other() {
    let ticks: u64 = kani::any();
    let bias: i32 = kani::any();
    kani::assume(ticks <= LARGEST);
    if let Some(local) = shifted(ticks, bias, Way::ToLocal) {
        assert!(local <= LARGEST);
        assert!(shifted(local, bias, Way::ToUtc) == Some(ticks));
    } else {
        assert!(ticks_of(bias) != 0);
    }
}

/// 切り替えの日は、その月の中のその曜日で、その月の `week` 番目か、無ければ最後の週にある。
#[kani::proof]
#[kani::unwind(1)]
fn cut_days_are_the_named_weekday() {
    let (weekday, week, first, length): (u8, u8, u8, u8) = kani::any();
    kani::assume(first < 7 && (length == 0 || (length >= 28 && length <= 31)));
    let (first, length, wide) = (u64::from(first), u64::from(length), u64::from(week));
    let found = cut_day(CutDay { weekday: u64::from(weekday), week: wide, first, length });
    assert!(found.is_some() == (wide >= 1 && wide <= 5 && length != 0));
    if let Some(day) = found {
        assert!(day >= 1 && day <= length);
        assert!((first + day - 1) % 7 == u64::from(weekday) % 7);
        assert!((day - 1) / 7 == wide - 1 || (wide == 5 && day + 7 > length));
    }
}
