//! 描画先とビットマップの画素。画素は形式のバイトの並びのまま持ち、読み書きは画素の範囲を [`Area`] で受ける。

use super::form::{Format, IGNORED};
use crate::guest::host_len;

/// 一枚の画素のバイト数の限り。これより大きい物は実機では作れるが、ここでは持てない。
const HUGE: usize = 0x1000_0000;

/// 青、緑、赤、透けの並びの一つの画素。
pub(super) type Pixel = [u8; 4];

/// 画素の範囲。右と下の端は入らない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Area {
    /// 左の端。
    pub(super) left: u32,
    /// 上の端。
    pub(super) top: u32,
    /// 右の端。
    pub(super) right: u32,
    /// 下の端。
    pub(super) bottom: u32,
}

/// 画素の並び。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Image {
    /// 幅と高さ。
    pixels: [u32; 2],
    /// 画素の形式。
    format: Format,
    /// 上の行から順の画素のバイト。
    data: Vec<u8>,
}

impl Area {
    /// 幅と高さが `pixels` の画素の全て。
    ///
    /// # 契約
    /// - 後: 左上から `pixels` の範囲 @kani(d2d_areas_meet)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (写すだけ)
    #[flux_rs::spec(fn([u32; 2]) -> Area)]
    pub(super) const fn whole([right, bottom]: [u32; 2]) -> Area {
        Area { left: 0, top: 0, right, bottom }
    }

    /// `other` と重なる範囲。
    ///
    /// # 契約
    /// - 後: どちらにもある画素の範囲。重ならなければ、画素の無い範囲 @kani(d2d_areas_meet)
    ///
    /// 篩型で絞らない: 範囲はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(Self, Self) -> Self)]
    pub(super) fn meet(self, other: Area) -> Area {
        Area { left: self.left.max(other.left), top: self.top.max(other.top), right: self.right.min(other.right), bottom: self.bottom.min(other.bottom) }
    }

    /// 幅と高さ。
    ///
    /// # 契約
    /// - 後: 幅と高さ。逆さまの向きは 0 @kani(d2d_areas_meet)
    pub(super) const fn size(self) -> [u32; 2] {
        [self.right.saturating_sub(self.left), self.bottom.saturating_sub(self.top)]
    }

    /// 全ての画素の位置 (上の行から、左から)。
    ///
    /// # 契約
    /// - 後: 範囲の画素の (横、縦) が一度ずつ
    pub(super) fn places(self) -> impl Iterator<Item = (u32, u32)> {
        (self.top..self.bottom).flat_map(move |y| (self.left..self.right).map(move |x| (x, y)))
    }
}

impl Image {
    /// 画素の無い並び。
    const NONE: Image = Image { pixels: [0, 0], format: Format { code: 0, alpha: IGNORED }, data: Vec::new() };

    /// 画素を取り出し、代わりに [`Image::NONE`] を置く。描く間だけ、オブジェクトの表と画素を別々に借りるために使う。
    ///
    /// # 契約
    /// - 後: 持っていた画素。自身は画素が無い @kani(d2d_images_are_taken)
    /// - 変える: self
    pub(super) const fn take(&mut self) -> Image {
        core::mem::replace(self, Image::NONE)
    }

    /// 全てのバイトが 0 の、幅と高さが `pixels` の画素。
    ///
    /// # 契約
    /// - 拒む: バイト数が [`HUGE`] より大きければ `None`
    /// - 後: 全てのバイトが 0 (透けを見ない形式では黒) @test(sake::guests d2dpaint::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (大き過ぎれば `None`)
    #[flux_rs::spec(fn([u32; 2], Format) -> Option<Image>)]
    pub(super) fn new(pixels: [u32; 2], format: Format) -> Option<Image> {
        let [width, height] = pixels.map(host_len);
        let len = width.checked_mul(height)?.checked_mul(format.bytes()).filter(|len| *len <= HUGE)?;
        Some(Image { pixels, format, data: vec![0; len] })
    }

    /// 幅と高さ。
    ///
    /// # 契約
    /// - 後: 作ったときの大きさ @test(sake::guests d2dbitmap::the_default_host_matches_windows)
    pub(super) const fn pixels(&self) -> [u32; 2] {
        self.pixels
    }

    /// 画素の形式。
    ///
    /// # 契約
    /// - 後: 作ったときの形式 @test(sake::guests d2dbitmap::the_default_host_matches_windows)
    pub(super) const fn format(&self) -> Format {
        self.format
    }

    /// 位置 (`x`, `y`) から `count` 個の画素のバイトの、並びの中の範囲。
    ///
    /// # 契約
    /// - 拒む: 一つでも画素の外なら `None`
    /// - 後: 行の中の続いた範囲
    ///
    /// 篩型で絞らない: 位置はどの値でも (外は `None`)
    #[flux_rs::spec(fn(&Self, u32, u32, u32) -> Option<Range<usize>>)]
    fn span(&self, x: u32, y: u32, count: u32) -> Option<core::ops::Range<usize>> {
        let [width, height] = self.pixels;
        if y >= height || x.checked_add(count)? > width {
            return None;
        }
        let size = self.format.bytes();
        let start = host_len(y).checked_mul(host_len(width))?.checked_add(host_len(x))?.checked_mul(size)?;
        Some(start..host_len(count).checked_mul(size)?.checked_add(start)?)
    }

    /// 位置 (`x`, `y`) から `count` 個の画素のバイト。
    ///
    /// # 契約
    /// - 拒む: 一つでも画素の外なら `None`
    /// - 後: 形式のままのバイト @test(sake::guests d2dpaint::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも (外は `None`)
    #[flux_rs::spec(fn(&Self, u32, u32, u32) -> Option<&[u8]>)]
    pub(super) fn row(&self, x: u32, y: u32, count: u32) -> Option<&[u8]> {
        self.data.get(self.span(x, y, count)?)
    }

    /// 位置 (`x`, `y`) からの画素に、形式のままのバイト `bytes` を書く。
    ///
    /// # 契約
    /// - 後: `bytes` の画素の分が変わる。画素の外へ出るか、画素の途中で終わるなら何も変えない @test(sake::guests d2dpaint::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置はどの値でも (外は書かない)
    #[flux_rs::spec(fn(&mut Self, u32, u32, &[u8]))]
    pub(super) fn put_row(&mut self, x: u32, y: u32, bytes: &[u8]) {
        let count = bytes.len().checked_div(self.format.bytes()).and_then(|count| u32::try_from(count).ok());
        let Some(span) = count.and_then(|count| self.span(x, y, count)) else { return };
        if let Some(held) = self.data.get_mut(span).filter(|held| held.len() == bytes.len()) {
            held.copy_from_slice(bytes);
        }
    }

    /// 位置 (`x`, `y`) の画素の色。
    ///
    /// # 契約
    /// - 拒む: 画素の外か、色を 1 バイトずつ持たない形式なら `None`
    /// - 後: 青、緑、赤、透け。透けを見ない形式の透けは 255 @test(sake::guests d2dpaint::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも (外は `None`)
    #[flux_rs::spec(fn(&Self, u32, u32) -> Option<[u8; 4]>)]
    pub(super) fn color(&self, x: u32, y: u32) -> Option<Pixel> {
        let order = self.format.order()?;
        let held = self.row(x, y, 1)?;
        let [blue, green, red, alpha] = order.map(|at| held.get(at).copied().unwrap_or(0));
        Some([blue, green, red, if self.format.alpha == IGNORED { 255 } else { alpha }])
    }

    /// 位置 (`x`, `y`) の画素に色 `color` を書く。
    ///
    /// # 契約
    /// - 後: 形式の並びで書く。画素の外か、色を 1 バイトずつ持たない形式なら何も変えない @test(sake::guests d2dpaint::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置と色はどの値でも (外は書かない)
    #[flux_rs::spec(fn(&mut Self, u32, u32, [u8; 4]))]
    pub(super) fn paint(&mut self, x: u32, y: u32, color: Pixel) {
        let Some(order) = self.format.order() else { return };
        let Some(held) = self.span(x, y, 1).and_then(|span| self.data.get_mut(span)) else { return };
        for (at, value) in order.into_iter().zip(color) {
            if let Some(byte) = held.get_mut(at) {
                *byte = value;
            }
        }
    }

    /// `from` の範囲 `area` の画素を、位置 (`x`, `y`) から写す。
    ///
    /// # 契約
    /// - 後: `from` とここの画素の両方にある所だけが、行ごとに `from` のバイトになる @test(sake::guests d2dpaint::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置と範囲はどの値でも (外は写さない)
    #[flux_rs::spec(fn(&mut Self, [u32; 2], &Image, Area))]
    pub(super) fn copy(&mut self, [x, y]: [u32; 2], from: &Image, area: Area) {
        let [width, height] = self.pixels;
        let [across, down] = area.meet(Area::whole(from.pixels)).size();
        let count = across.min(width.saturating_sub(x));
        for row in 0..down.min(height.saturating_sub(y)) {
            if let Some(bytes) = from.row(area.left, area.top.saturating_add(row), count) {
                self.put_row(x, y.saturating_add(row), bytes);
            }
        }
    }
}
