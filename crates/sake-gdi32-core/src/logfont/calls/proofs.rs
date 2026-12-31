//! CreateFontIndirectW の名前の欄 (`padded`) の、長さ 0..33 の任意の ANSI の名前についての性質と、CreateFont の引数の並べ方 (`header_of`)。
//! UTF-16 から ANSI への変換と Windows 実機との照合は guest/fontw.c の縦断試験。

use sake_winapi::args::{Bool32, Extent, Number};
use sake_winapi::guest::Va;

use super::{FACE_LEN, header_of, padded};

/// 32 バイトまでは前に置いて後ろを 0 で埋め、33 バイトは断る。
#[kani::proof]
#[kani::unwind(34)]
fn gdi_font_padded() {
    let bytes: [u8; FACE_LEN + 1] = kani::any();
    let length: usize = kani::any();
    kani::assume(length <= bytes.len());
    let name = &bytes[..length];
    match padded(name) {
        None => assert!(length > FACE_LEN),
        Some(face) => {
            assert!(length <= FACE_LEN);
            let at: usize = kani::any();
            kani::assume(at < FACE_LEN);
            assert_eq!(face[at], if at < length { name[at] } else { 0 });
        }
    }
}

/// 任意の引数で、LONG の欄はそのまま、BYTE の欄は引数の下位のバイトが LOGFONT の順に並ぶこと。
#[kani::proof]
#[kani::unwind(5)]
fn gdi_font_header() {
    let (longs, marks, shape): ([u32; 5], [u32; 4], [u32; 4]) = (kani::any(), kani::any(), kani::any());
    let [height, width, escapement, orientation, weight] = longs;
    let [italic, underline, strike_out, char_set] = marks;
    let [out_precision, clip_precision, quality, pitch_and_family] = shape;
    let place = (Extent(height.cast_signed()), Extent(width.cast_signed()), Number(escapement), Number(orientation), Number(weight));
    let style = (Bool32(italic), Bool32(underline), Bool32(strike_out), Number(char_set));
    let quality = (Number(out_precision), Number(clip_precision), Number(quality), Number(pitch_and_family));
    let header = header_of((place.0, place.1, place.2, place.3, place.4, style.0, style.1, style.2, style.3, quality.0, quality.1, quality.2, quality.3, Va::new(kani::any())));
    let long: usize = kani::any();
    kani::assume(long < longs.len());
    assert_eq!(header[long], longs[long]);
    let byte: usize = kani::any();
    kani::assume(byte < marks.len());
    assert_eq!(header[5].to_le_bytes()[byte], marks[byte].to_le_bytes()[0]);
    assert_eq!(header[6].to_le_bytes()[byte], shape[byte].to_le_bytes()[0]);
}

/// 任意の軸の数で、最上位のビットの立つ数だけを断り、16 までだけが作れる。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_font_axes() {
    let axes: u32 = kani::any();
    match super::axes_fit(axes) {
        None => assert!(axes.cast_signed() < 0),
        Some(fits) => assert!(axes.cast_signed() >= 0 && fits == (axes <= 16)),
    }
}
