//! EM_STREAMIN の形式の Kani の検証。

use super::Format;

#[kani::proof]
#[kani::unwind(1)]
fn user_stream_formats() {
    let wparam: u32 = kani::any();
    match Format::of(wparam) {
        Some(format) => assert!(wparam == 1 && format == Format::Text && format.chunk() == 0xFFE || wparam == 2 && format == Format::Rtf && format.chunk() == 0xFFC),
        None => assert!(wparam != 1 && wparam != 2),
    }
}
