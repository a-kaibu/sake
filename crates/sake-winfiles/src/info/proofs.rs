//! ファイルの情報の欄の並びと時刻の求めの性質。Windows 実機との照合は guest/attrex.c・guest/fileinfo.c の縦断試験。

use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::files::attributes::{Attributes, Marks};

use super::layout::*;
use super::wish;
use crate::stamps::{Stamp, Wish};

/// 全ての時刻で: 0 は何もせず、全てのビットが立つ値は動かさず、他の負の値は拒み、残りはその時刻に決める。
#[kani::proof]
#[kani::unwind(1)]
fn file_time_wishes() {
    let time: u64 = kani::any();
    match wish(time) {
        Ok(Wish::Leave) => assert_eq!(time, 0),
        Ok(Wish::Pin) => assert_eq!(time, u64::MAX),
        Ok(Wish::Set(set)) => assert!(set == time && time != 0 && time < 1 << 63),
        Err(case) => assert!(case == Kernel32Case::UnmeasuredFileTime && time >= 1 << 63 && time != u64::MAX),
    }
}

/// 欄はどれも元の値の半分で、時刻は下の半分が、長さと番号は上の半分が先に並ぶ。
#[kani::proof]
#[kani::unwind(53)]
fn stat_fields() {
    let stamp = Stamp { created: kani::any(), accessed: kani::any(), written: kani::any(), number: kani::any() };
    let (attributes, len, links): (u32, u64, u32) = (kani::any(), kani::any(), kani::any());
    let whole = |low: u32, high: u32| (high as u64) << 32 | low as u64;
    let data = attribute_data(attributes, stamp, len);
    assert_eq!(data[0], attributes);
    assert_eq!([whole(data[1], data[2]), whole(data[3], data[4]), whole(data[5], data[6])], [stamp.created, stamp.accessed, stamp.written]);
    assert_eq!(whole(data[8], data[7]), len);
    assert_eq!(data[1..7], times(stamp));
    let info = handle_information(Listing { attributes, stamp, len, links });
    assert_eq!(info[..7], data[..7]);
    assert_eq!((info[7], info[10]), (VOLUME_SERIAL, links));
    assert_eq!(whole(info[9], info[8]), len);
    assert_eq!(whole(info[12], info[11]), stamp.number);
    let pipe = pipe_information(PipeListing { len, number: stamp.number });
    assert_eq!(pipe[..8], [0x80, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!((pipe[8], pipe[9], pipe[10]), (info[8], info[9], LINKS));
    assert_eq!(pipe[11..], info[11..]);
}

/// 覚えていない名前のファイルは ARCHIVE (0x20)、ディレクトリは DIRECTORY (0x10) だけで、覚えた印はその種類のときだけ答えに出る。
#[kani::proof]
#[kani::unwind(1)]
fn file_attribute_bits_of_files() {
    let bits: u32 = kani::any();
    let marks = Attributes::set(bits);
    assert_eq!(file_bits(None), 0x20);
    assert_eq!(directory_bits(None), 0x10);
    assert_eq!(file_bits(Some(Marks::Directory(marks))), 0x20);
    assert_eq!(directory_bits(Some(Marks::File(marks))), 0x10);
    assert_eq!(file_bits(Some(Marks::File(marks))), marks.file_bits());
    assert_eq!(directory_bits(Some(Marks::Directory(marks))), marks.directory_bits());
    assert_eq!(file_bits(Some(Marks::File(Attributes::created(0x100)))), 0x120);
}
