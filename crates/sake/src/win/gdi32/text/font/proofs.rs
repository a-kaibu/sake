//! CreateFontIndirectW の名前の欄 (`padded`) の、長さ 0..33 の任意の ANSI の名前についての性質。
//! UTF-16 から ANSI への変換と Windows 実機との照合は guest/fontw.c の縦断試験。

use super::{FACE_LEN, padded};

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
