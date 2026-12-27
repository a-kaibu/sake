//! 装置のビットマップの上の 8 ビットの Kani ハーネス。

use crate::state::{Device, Format, Spare};
use crate::surface::Rgb;

/// 三画素の、任意の上の 8 ビットを覚えたか覚えていない装置のビットマップ。
fn three(format: Format) -> (Device, [u8; 3]) {
    let black = Rgb { red: 0, green: 0, blue: 0 };
    let tops: [u8; 3] = kani::any();
    let kept: bool = kani::any();
    let spare = if kept { Spare::Kept(tops.to_vec()) } else { Spare::Zero };
    (Device { width: 3, height: 1, format, pixels: vec![black; 3], spare }, if kept { tops } else { [0; 3] })
}

/// 塗った範囲の画素だけが塗った値になり、他の画素と白黒のビットマップは変わらないこと。
#[kani::proof]
#[kani::unwind(6)]
fn gdi_spare_painted() {
    let format = if kani::any() { Format::Screen } else { Format::Mono };
    let (mut device, before) = three(format);
    let (start, end): (usize, usize) = (kani::any(), kani::any());
    kani::assume(start <= end && end <= 3);
    let top: u8 = kani::any();
    device.paint_spare(start..end, top);
    for index in 0..3 {
        let inside = format == Format::Screen && start <= index && index < end;
        assert_eq!(device.spare_of(index), if inside { top } else { before[index] });
    }
}

/// 書いた画素だけが、書いた 32 ビットの上の 8 ビットになり、他の画素と白黒のビットマップは変わらないこと。
#[kani::proof]
#[kani::unwind(6)]
fn gdi_spare_written() {
    let format = if kani::any() { Format::Screen } else { Format::Mono };
    let (mut device, before) = three(format);
    let bytes: [u8; 8] = kani::any();
    let start: usize = kani::any();
    kani::assume(start <= 1);
    device.write_spare(start, &bytes);
    for index in 0..3 {
        let inside = format == Format::Screen && start <= index && index < start + 2;
        assert_eq!(device.spare_of(index), if inside { bytes[(index - start) * 4 + 3] } else { before[index] });
    }
}

/// 書いた 32 ビットの値がそのまま読め、他の画素は変わらず、外の範囲と白黒のビットマップは何も変えずに拒むこと。
#[kani::proof]
#[kani::unwind(6)]
fn gdi_raws_round_trip() {
    let format = if kani::any() { Format::Screen } else { Format::Mono };
    let (mut device, tops) = three(format);
    let raws: [u32; 2] = kani::any();
    let start: usize = kani::any();
    let written = device.write_raws(start, &raws).is_some();
    assert_eq!(written, format == Format::Screen && start <= 1);
    let mut now = Vec::with_capacity(3);
    assert!(device.raws(0..3, &mut now).is_some());
    for index in 0..3 {
        let inside = written && start <= index && index < start + 2;
        assert_eq!(now[index], if inside { raws[index - start] } else { u32::from(tops[index]) << 24 });
    }
    assert!(device.raws(1..4, &mut now).is_none() && now.len() == 3);
    let every = device.every_raw();
    assert_eq!(every.len(), 3);
    for index in 0..3 {
        assert_eq!(every[index], now[index]);
    }
}
