//! ファイルの情報の欄の並び (`times`・`attribute_data`・`handle_information`) の性質。Windows 実機との照合は guest/attrex.c・
//! guest/fileinfo.c の縦断試験。

use super::{LINKS, VOLUME_SERIAL, attribute_data, handle_information, pipe_information, times};
use crate::svc::stamps::Stamp;

/// 欄はどれも元の値の半分で、時刻は下の半分が、長さと番号は上の半分が先に並ぶ。
#[kani::proof]
#[kani::unwind(53)]
fn stat_fields() {
    let stamp = Stamp { created: kani::any(), written: kani::any(), number: kani::any() };
    let (attributes, len): (u32, u64) = (kani::any(), kani::any());
    let whole = |low: u32, high: u32| (high as u64) << 32 | low as u64;
    let data = attribute_data(attributes, stamp, len);
    assert_eq!(data[0], attributes);
    assert_eq!([whole(data[1], data[2]), whole(data[3], data[4]), whole(data[5], data[6])], [stamp.created, stamp.accessed(), stamp.written]);
    assert_eq!(whole(data[8], data[7]), len);
    assert_eq!(data[1..7], times(stamp));
    let info = handle_information(attributes, stamp, len);
    assert_eq!(info[..7], data[..7]);
    assert_eq!((info[7], info[10]), (VOLUME_SERIAL, LINKS));
    assert_eq!(whole(info[9], info[8]), len);
    assert_eq!(whole(info[12], info[11]), stamp.number);
    let pipe = pipe_information(len, stamp.number);
    assert_eq!(pipe[..8], [0x80, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(pipe[8..], info[8..]);
}
