//! 音の形式の証明。Windows 実機との照合は guest/wasapiclient.c の縦断試験。

use super::{CHANNELS, CHANNELS, RATE, Sample, Shape, Verdict, narrowed};

/// 任意の欄の形式で: 受け入れるのは混ぜる形式と周波数・チャンネルの数が同じで、フレームの大きさが表し方と合うときだけ。
#[kani::proof]
#[kani::unwind(1)]
fn wasapi_verdicts() {
    let shape: Shape = kani::any();
    match shape.verdict() {
        Ok(Verdict::Accepted(sample)) => {
            assert!(shape.rate == RATE && shape.channels == CHANNELS);
            assert_eq!(u32::from(shape.align), u32::from(sample.width()) * u32::from(CHANNELS));
            assert_eq!(shape.average, RATE * u32::from(sample.width()) * u32::from(CHANNELS));
            assert_eq!(shape.bits, sample.width() * 8);
        }
        Ok(Verdict::Different) => assert!(shape.rate != RATE || shape.channels != CHANNELS),
        Ok(Verdict::Broken) => {
            let align = u64::from(shape.channels) * u64::from(shape.bits / 8);
            assert!(u64::from(shape.align) != align || u64::from(shape.average) != u64::from(shape.rate) * align);
        }
        Err(_) => {}
    }
}

/// 任意の浮動小数点のビットで: 符号を変えると値の符号が変わり (端の -32768 と 32767 を除く)、絶対値が 1 以上なら端の値、2^-17 より小さければ 0。
#[kani::proof]
#[kani::unwind(1)]
fn wasapi_narrowed() {
    let bits: u32 = kani::any();
    let (plus, minus) = (narrowed(bits & 0x7FFF_FFFF), narrowed(bits | 0x8000_0000));
    assert!(plus >= 0 && minus <= 0);
    assert!(minus == -plus || (plus == i16::MAX && minus == i16::MIN));
    let size = bits & 0x7FFF_FFFF;
    if (0x3F80_0000..=0x7F80_0000).contains(&size) {
        assert!(plus == i16::MAX && minus == i16::MIN);
    }
    if size < 0x3780_0000 || size > 0x7F80_0000 {
        assert!(plus == 0 && minus == 0);
    }
}
