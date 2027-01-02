//! 写しの仕方と、写す元。

use super::*;

/// 同じ面の中の転送が、転送元の写しからの転送と違うところ。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Within {
    /// 転送先の矩形の左に余分に書く画素の数 (3 まで)。
    pub extra: u8,
    /// 拡大と縮小を [`Scale::Floor`] でする。
    pub floor: bool,
}

/// 同じ面の中の、`from` から `to` への転送の違い。`plain` はキーも鏡映も無い転送。
///
/// 実機の規則 (kikizake dd8 の overlap8・ddraw の overlapstretch): 重なる矩形の拡大と縮小は [`Scale::Floor`]。
/// 8 ビットの面で、右へ (下へは動かず) ずらす重なる等倍の転送は、転送元の右端が 4 の倍数で幅が 4 以上なら、
/// 動かす幅を 4 で割った余りの数だけ、転送先の左の画素も書く。
///
/// # 契約
/// - 後: 重ならなければ違いは無い。余分な画素は 3 つまでで、8 ビットの等倍の `plain` な転送にだけある。拡大と縮小の違いは重なるときにだけある @kani(ddraw_overlaps_differ_only_when_they_share_pixels) @test(overlaps_change_only_what_windows_changes)
#[must_use]
pub fn within(format: Format, from: Rect, to: Rect, plain: bool) -> Within {
    const NONE: Within = Within { extra: 0, floor: false };
    if from.overlap(to).is_none() {
        return NONE;
    }
    if from.size() != to.size() {
        return Within { extra: 0, floor: true };
    }
    let aligned = from.right.trailing_zeros() >= 2 && from.size().width >= 4;
    let across = distance(from.left, to.left).absent(Absent::OutOfRange, 0);
    if format != Format::Indexed8 || !plain || !aligned || to.top > from.top {
        return NONE;
    }
    Within { extra: across.to_le_bytes()[0] & 3, floor: false }
}

/// 一つの転送。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Transfer {
    /// 転送元の矩形。
    pub from: Rect,
    /// 転送先の矩形。
    pub to: Rect,
    /// 転送元の色のキー (当たる画素は書かない)。
    pub key: Option<Key>,
    /// 鏡映。
    pub mirror: Mirror,
    /// 同じ面の中の転送の違い ([`within`])。違う面なら既定。
    pub within: Within,
    /// 拡大と縮小をするもの。
    pub means: Means,
    /// 形式の変換。無ければ画素のビットをそのまま写す。
    pub tint: Option<Tint>,
}

/// 転送をするもの。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Means {
    /// CPU (DirectDraw のソフトウェアの転送)。
    #[default]
    Processor,
    /// 表示装置 ([`Scale::Device`])。
    Device,
    /// 表示装置が A4R4G4B4 から別の形式へ写すとき ([`Scale::DeviceAlpha`])。
    DeviceAlpha,
    /// 表示装置の、一つの面の中の重なる縦の拡大 ([`Scale::DeviceOver`])。
    DeviceOver,
    /// 主面のウィンドウへの写し ([`Scale::Middle`])。
    Window,
}

impl Transfer {
    /// キーも鏡映も無い転送。
    ///
    /// # 契約
    /// - 後: `from` から `to` への、キー・鏡映・同じ面の中の違いの無い転送 @test(transfers_repeat_pixels)
    #[must_use]
    pub fn plain(from: Rect, to: Rect) -> Transfer {
        Transfer { from, to, key: None, mirror: Mirror::default(), within: Within::default(), means: Means::Processor, tint: None }
    }

    /// 形式 `format` の面での、横と縦の写像の種類。
    ///
    /// # 契約
    /// - 後: 表示装置ならその写像。CPU なら、24 ビットの面、どちらかの鏡映、重なる面の中の拡大と縮小なら両方 [`Scale::Floor`]、ほかは横と縦 @test(transfers_follow_the_pixel_model)
    pub(super) const fn scales(&self, format: Format) -> (Scale, Scale) {
        match self.means {
            Means::Processor => {}
            Means::Device => return (Scale::Device, Scale::Device),
            Means::DeviceAlpha => return (Scale::DeviceAlpha, Scale::DeviceAlpha),
            Means::DeviceOver => return (Scale::DeviceOver, Scale::DeviceOver),
            Means::Window => return (Scale::Middle, Scale::Middle),
        }
        if format.bytes() == 3 || self.mirror.across || self.mirror.down || self.within.floor {
            (Scale::Floor, Scale::Floor)
        } else {
            (Scale::Across, Scale::Down)
        }
    }
}

/// 転送元の画素。
#[derive(Clone, Copy, Debug)]
pub struct Source<'a> {
    /// 画素のバイト列。
    pub bytes: &'a [u8],
    /// 画素の並び。
    pub plane: Plane,
    /// `bytes` のすぐ前の 3 バイト。転送先の左に余分に書く画素だけが読む。
    pub lead: [u8; 3],
}
