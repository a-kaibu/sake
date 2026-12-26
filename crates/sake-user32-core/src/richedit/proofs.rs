//! RICHEDIT の行の置き方と CHARFORMATA の頭の Kani の検証。

use super::{Rows, format_head};

/// 日本語 (128) の行は、文字の高さに、その 15 % との差が半画素以下の余白を上と下に足し、他の組の行は文字の高さのまま。文字の高さは 16 ビット。
#[kani::proof]
#[kani::unwind(1)]
fn user_rich_rows() {
    let (charset, text): (u8, u16) = (kani::any(), kani::any());
    let placed = Rows::of(charset, i64::from(text));
    assert_eq!(placed.height, i64::from(text) + 2 * placed.above);
    if charset == 128 {
        let off = 100 * placed.above - 15 * i64::from(text);
        assert!((-50..=50).contains(&off));
    } else {
        assert_eq!(placed.above, 0);
    }
}

/// CHARFORMATA の頭は、太さが 400 で飾りが無く、twip の高さが 32 ビットに収まるときだけでき、高さはその twip。任意の書体。
#[kani::proof]
#[kani::unwind(1)]
fn user_rich_format() {
    let (height, weight, decorations): (i32, u32, (u8, u8, u8)) = kani::any();
    let twips = u64::from(height.unsigned_abs()) * 15;
    let measured = weight == 400 && decorations == (0, 0, 0) && twips <= u64::from(u32::MAX);
    match format_head(height, weight, decorations) {
        None => assert!(!measured),
        Some([size, mask, effects, tall, offset, color]) => {
            assert!(measured && u64::from(tall) == twips);
            assert_eq!((size, mask, effects, offset, color), (60, 0xF800_003F, 0x4000_0000, 0, 0));
        }
    }
}
