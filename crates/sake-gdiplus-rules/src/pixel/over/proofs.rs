//! 背景に重ねた画素の、全ての値についての性質。

use super::{Background, Over};

/// 不透明度は変わらず、不透明な画素は背景によらず、透明な画素は背景の色になる。黒い背景は、不透明度が 0 でなければ画素を変えない。
#[kani::proof]
#[kani::unwind(5)]
fn gdiplus_laid_pixels() {
    let pixel: [u8; 4] = kani::any();
    let under: [u8; 4] = kani::any();
    let laid = Over(pixel).onto(Background(under));
    assert!(laid[3] == pixel[3]);
    if pixel[3] == u8::MAX {
        assert!(laid == pixel);
    }
    if pixel[3] == 0 {
        assert!(laid[..3] == under[..3]);
    } else {
        assert!(laid[0] >= pixel[0] && laid[1] >= pixel[1] && laid[2] >= pixel[2]);
        assert!(under[..3] != [0; 3] || laid == pixel);
    }
}
