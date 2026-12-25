//! 色の値の変換の、全ての値についての性質。

use super::{LEAST, Way, level, narrowed, narrowed_alpha, premultiplied, turned, unmultiplied, widened, widened_alpha};
use crate::win::gdiplus::image::format::PixelFormat;
use crate::win::gdiplus::image::palette::Palette;

/// 掛けた値は元の値も不透明度も超えず、不透明度が最大なら掛けても戻しても変わらない。
#[kani::proof]
#[kani::unwind(1)]
fn gdiplus_premultiplied() {
    let (value, alpha): (u8, u8) = (kani::any(), kani::any());
    let product = premultiplied(value, alpha);
    assert!(u32::from(product) == (u32::from(value) * u32::from(alpha) + 127) / 255);
    assert!(product <= value && product <= alpha);
    if alpha == 255 {
        assert!(product == value && unmultiplied(value, alpha) == value);
    }
    if alpha == 0 {
        assert!(unmultiplied(value, alpha) == value);
    }
}

/// 8 ビットの色の値は 16 ビットを経ても戻り、16 ビットの値は表の区切りの間に入る。
#[kani::proof]
#[kani::unwind(9)]
fn gdiplus_wide_channels() {
    let value: u8 = kani::any();
    assert!(widened(value) <= 8192 && narrowed(widened(value)) == value);
    assert!(widened_alpha(value) <= 8192 && narrowed_alpha(widened_alpha(value)) <= value);
    let word: u16 = kani::any();
    let (level, narrow) = (level(word), narrowed(word));
    assert!(level <= 8192 && LEAST[usize::from(narrow)] <= level);
    assert!(narrow == 255 || LEAST[usize::from(narrow) + 1] > level);
}

/// 同じ並びの変換は、読むときはどの並びのどの値も変えず、番号を選ばない。書くときに変えるのは番号と使わないバイトだけ。
#[kani::proof]
#[kani::unwind(1)]
fn gdiplus_same_format_keeps_pixels() {
    let (format, value): (PixelFormat, u64) = (kani::any(), kani::any());
    let palette = Palette::default();
    assert!(turned(Way::Read, (format, &palette), format, value, |_| panic!("番号を選んだ")) == Some(value));
    let written = turned(Way::Write, (format, &palette), format, value, |_| Some(7));
    match format {
        PixelFormat::Index1 | PixelFormat::Index4 | PixelFormat::Index8 => assert!(written == Some(7)),
        PixelFormat::Rgb32 => assert!(written == Some(value & 0xff_ffff | 0xff00_0000)),
        PixelFormat::Undefined | PixelFormat::Gray16 | PixelFormat::Cmyk32 => assert!(written.is_none()),
        _ => assert!(written == Some(value)),
    }
}
