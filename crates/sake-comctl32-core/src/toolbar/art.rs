//! CreateToolbarEx の Windows の画像の帯に描く、sake の自前の絵。Windows の絵は Microsoft のものなので持たず、画素は違う
//! (docs/measured/comctl32.md)。

use sake_geom::Rect;

/// IDB_VIEW_SMALL_COLOR。
const VIEW_SMALL_COLOR: u32 = 4;
/// VIEW_PARENTFOLDER。
const PARENT_FOLDER: i32 = 8;

const DARK_YELLOW: u32 = 0x00A0_7820;
const YELLOW: u32 = 0x00E8_B84A;
const GREEN: u32 = 0x0020_8040;

/// 左・上・右・下 (右と下は含まない) の矩形と色 (0x00RRGGBB)。後の物が上。
pub(super) type Layer = (Rect<i32>, u32);

const fn layer(left: i32, top: i32, right: i32, bottom: i32, color: u32) -> Layer {
    (Rect { left, top, right, bottom }, color)
}

/// 上のフォルダーへ: 上向きの矢印を持つフォルダー。
const PARENT_FOLDER_ART: [Layer; 7] = [
    layer(1, 2, 7, 4, DARK_YELLOW),
    layer(1, 3, 15, 15, DARK_YELLOW),
    layer(2, 5, 14, 14, YELLOW),
    layer(7, 6, 9, 7, GREEN),
    layer(6, 7, 10, 8, GREEN),
    layer(5, 8, 11, 9, GREEN),
    layer(7, 9, 9, 13, GREEN),
];

/// 画像の帯 `strip` の `index` 番目の絵 (16 × 16)。自前の絵の無い画像は `None`。
pub(super) const fn picture(strip: u32, index: i32) -> Option<&'static [Layer]> {
    match (strip, index) {
        (VIEW_SMALL_COLOR, PARENT_FOLDER) => Some(&PARENT_FOLDER_ART),
        _ => None,
    }
}
