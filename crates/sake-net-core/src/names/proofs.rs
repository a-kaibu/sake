//! 名前の字の種類と比べ方の性質。Windows 実機との照合は guest/dnsname.c・guest/dnsmore.c の縦断試験。

use super::{DOT, Status, same_name, unit_status, without_dot};

/// ASCII の大文字の写し。
fn upper(unit: u16) -> u16 {
    if (0x61..=0x7A).contains(&unit) { unit - 0x20 } else { unit }
}

/// 任意の単位で、英数字と `-` と ASCII でない字だけが使え、`_` だけが RFC の外。
#[kani::proof]
#[kani::unwind(1)]
fn dns_unit_rules() {
    let unit: u16 = kani::any();
    let plain = u8::try_from(unit).is_ok_and(|byte| byte.is_ascii_alphanumeric() || byte == b'-');
    let expected = if plain || unit >= 0x80 {
        Status::Valid
    } else if unit == u16::from(b'_') {
        Status::NonRfc
    } else {
        Status::BadUnit
    };
    assert_eq!(unit_status(unit), expected);
}

/// 長さ 2 までの任意の ASCII の名前で、比べ方は対称で、自分自身と、終わりに `.` を足した名前と同じ。
#[kani::proof]
#[kani::unwind(5)]
fn dns_compare_rules() {
    let units: [u16; 4] = kani::any();
    for unit in units {
        kani::assume(unit < 0x80);
    }
    let left = &units[..2];
    let right = &units[2..];
    assert_eq!(same_name(left, right, upper), same_name(right, left, upper));
    assert_eq!(same_name(left, left, upper), Some(true));
    let dotted = [units[0], units[1], DOT];
    assert_eq!(same_name(left, &dotted, upper), Some(true));
    assert_eq!(without_dot(&dotted).len(), 2);
}
