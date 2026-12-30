//! 装置を作ったときの変換の行列。

/// 単位行列の並び (種類 1 から 6。0 は使わないが単位で埋める)。
pub(in crate::ddraw) fn identity_transforms() -> [[u32; 16]; 7] {
    let mut transforms = [[0u32; 16]; 7];
    for slot in &mut transforms {
        slot[0] = 0x3F80_0000;
        slot[5] = 0x3F80_0000;
        slot[10] = 0x3F80_0000;
        slot[15] = 0x3F80_0000;
    }
    transforms
}

