//! 装置のビットマップへ、行の画素を写す。見出しの語の読み方も持つ。

use sake_geom::Size;
use sake_num::{Absent, OrAbsent};
use sake_raster::color::Rgb;

use crate::mono;
use crate::state::Device;

/// 32 ビットの装置のビットマップの先頭の画素を、画素 4 バイトの並び `bytes` にする。4 バイト揃った画素の青・緑・赤と
/// 上の 8 ビットを、上の行から順に写す。揃わない終わりのバイトは写さない。
pub fn apply_screen_bits(device: &mut Device, bytes: &[u8]) {
    for (pixel, &[blue, green, red, _]) in device.pixels.iter_mut().zip(bytes.as_chunks::<4>().0) {
        *pixel = Rgb { red, green, blue };
    }
    device.write_spare(0, bytes);
}

/// ビット列を白黒の画素へ展開する ([`mono::unpack`])。
pub fn apply_mono_bits(device: &mut Device, bytes: &[u8]) {
    let size = Size { width: device.width, height: device.height };
    mono::unpack(&mut device.pixels, size, bytes);
}

/// 見出しの `at` バイト目からの 32 ビットの語 (見出しの外は 0)。
#[must_use]
pub fn header_word(header: &[u8], at: usize) -> u32 {
    sake_raster::pixels::read_le(header, sake_raster::geom::Span { start: at, len: 4 }).absent(Absent::PastEnd, 0)
}
