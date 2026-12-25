//! 検査和と見出しの性質。Windows 実機との照合は guest/checksum.c の縦断試験。

use super::{FIELD, Header, folded, header, image_sum, summed};

/// 任意の二つの語で、足す順は和を変えず、和は 16 ビットに収まる。
#[kani::proof]
#[kani::unwind(3)]
fn checksum_order() {
    let [a, b, c, d]: [u8; 4] = kani::any();
    let sum = summed(0, &[a, b, c, d]);
    assert_eq!(sum, summed(0, &[c, d, a, b]));
    assert!(sum <= 0xFFFF);
    assert_eq!(folded(0x1_FFFF), 0x1_0000);
}

/// 欄の 4 バイトがどの値でも、欄を除いた和は変わらない (見出しは 0 番地か 1 番地)。
#[kani::proof]
#[kani::unwind(50)]
fn checksum_ignores_its_field() {
    let mut image = [0u8; FIELD + 8];
    let place = usize::from(kani::any::<bool>());
    image[FIELD - 1] = kani::any();
    image[FIELD + 6] = kani::any();
    let before = image_sum(&image, place);
    let field: [u8; 4] = kani::any();
    image[FIELD + place] = field[0];
    image[FIELD + place + 1] = field[1];
    image[FIELD + place + 2] = field[2];
    image[FIELD + place + 3] = field[3];
    assert_eq!(image_sum(&image, place), before);
}

/// 見出しの位置の欄がどの値でも、見つけた見出しは FILE_HEADER より後ろまで像の中にある。
#[kani::proof]
#[kani::unwind(6)]
fn checksum_headers_stay_inside() {
    let mut image = [0u8; 0x60];
    image[0] = b'M';
    image[1] = b'Z';
    let place: [u8; 4] = kani::any();
    image[0x3C] = place[0];
    image[0x3D] = place[1];
    image[0x3E] = place[2];
    image[0x3F] = place[3];
    image[0x40] = b'P';
    image[0x41] = b'E';
    image[0x58] = kani::any();
    image[0x59] = kani::any();
    if let Header::Found(at) = header(&image) {
        assert_eq!(at, 0x40);
        assert!(image[0x58] == 0x0B && (image[0x59] == 1 || image[0x59] == 2));
    }
}
