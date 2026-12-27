//! 絵の中の場所: 大きさ・矩形・行の一部の写し・向きの変換。

#[cfg(kani)]
use paste::joined;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_num::{Absent, AtLeastOne as _, OrAbsent as _};
use sake_save::Save;
use crate::Format;

mod paste;

pub use paste::{Columns, copy_row, last_mask, paste_row};
use paste::{mirrored_line, pack, spread};

/// 絵の大きさ (画素)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Size {
    /// 幅。
    #[save(1)]
    pub width: u32,
    /// 高さ。
    #[save(2)]
    pub height: u32,
}

/// 絵の中の矩形 (画素)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Rect {
    /// 左端。
    #[save(1)]
    pub x: u32,
    /// 上端。
    #[save(2)]
    pub y: u32,
    /// 大きさ。
    #[save(3)]
    pub size: Size,
}

/// 絵の向きの変換: 元の絵のどの画素を見せるかを、縦横の入れ替えと、元の絵の横と縦の裏返しで表す (正方形の八つの向き)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Turn {
    #[save(1)]
    swap: bool,
    #[save(2)]
    across: bool,
    #[save(3)]
    down: bool,
}

impl Rect {
    /// この矩形の中の矩形 `inner` (この矩形の左上からの位置) を、この矩形と同じ絵の位置にする。
    ///
    /// # 契約
    /// - 拒む: `inner` がこの矩形からはみ出せば `None` @kani(inner_rectangles_stay_inside)
    /// - 後: この矩形に収まる矩形 @kani(inner_rectangles_stay_inside)
    #[must_use]
    pub fn part(self, inner: Rect) -> Option<Rect> {
        if !self.size.holds(inner) {
            return None;
        }
        Some(Rect { x: self.x.checked_add(inner.x)?, y: self.y.checked_add(inner.y)?, size: inner.size })
    }
}

impl Size {
    /// 絵が矩形を収めるか。
    ///
    /// # 契約
    /// - 後: 矩形の右端と下端が絵の中なら真 @kani(inner_rectangles_stay_inside)
    #[must_use]
    pub const fn holds(self, rect: Rect) -> bool {
        // 右端 = x + 幅 が桁あふれしないよう、残りの幅と比べる。
        rect.x <= self.width && rect.size.width <= self.width.wrapping_sub(rect.x) && rect.y <= self.height && rect.size.height <= self.height.wrapping_sub(rect.y)
    }

    /// 絵全体の矩形。
    ///
    /// # 契約
    /// - 後: 左上が 0 の、この大きさの矩形 @test(turns_match_the_measured_pictures)
    #[must_use]
    pub const fn full(self) -> Rect {
        Rect { x: 0, y: 0, size: self }
    }

    /// 幅も高さも `other` 以上か。
    ///
    /// # 契約
    /// - 後: `other` の絵が収まれば真 @kani(jpegs_shrink_by_halves)
    #[must_use]
    pub const fn covers(self, other: Size) -> bool {
        self.width >= other.width && self.height >= other.height
    }
}

/// 裏返すなら、長さ `length` の中の `start` から `count` 個の範囲を端から端へ移した始まり。
///
/// # 契約
/// - 拒む: 範囲がはみ出せば `None`
/// - 後: 裏返しても長さの中 @kani(turned_rectangles_show_the_same_pixels)
fn mirrored(flip: bool, length: u32, start: u32, count: u32) -> Option<u32> {
    let rest = length.checked_sub(start)?.checked_sub(count)?;
    Some(if flip { rest } else { start })
}

impl Turn {
    /// WICBitmapTransformOptions の語の向き: 横と縦の裏返し (8、16) をしてから、時計回りに 90 度の 0〜3 回 (下の 2 ビット) 回す。
    /// ほかのビットは見ない。
    ///
    /// # 契約
    /// - 後: 八つの向きの一つ @test(turns_match_the_measured_pictures)
    #[must_use]
    pub const fn of_options(options: u32) -> Turn {
        let (swap, across, down) = match options & 3 {
            0 => (false, false, false),
            1 => (true, false, true),
            2 => (false, true, true),
            _ => (true, true, false),
        };
        Turn { swap, across: across != (options & 8 != 0), down: down != (options & 16 != 0) }
    }

    /// 縦と横を入れ替えるか。
    ///
    /// # 契約
    /// - 後: 90 度か 270 度回す向きなら真 @test(turns_match_the_measured_pictures)
    #[must_use]
    pub const fn swaps(self) -> bool {
        self.swap
    }

    /// 元の絵の横を裏返すか (縦と横を入れ替えた後の横)。
    ///
    /// # 契約
    /// - 後: 元の絵の横の位置を右端から数えるなら真 @kani(turned_rectangles_show_the_same_pixels)
    #[must_use]
    pub const fn across(self) -> bool {
        self.across
    }

    /// 元の絵の縦を裏返すか (縦と横を入れ替えた後の縦)。
    ///
    /// # 契約
    /// - 後: 元の絵の縦の位置を下端から数えるなら真 @kani(turned_rectangles_show_the_same_pixels)
    #[must_use]
    pub const fn down(self) -> bool {
        self.down
    }

    /// 何も変えない向きか。
    ///
    /// # 契約
    /// - 後: 回さず裏返しもしなければ真 @test(turns_match_the_measured_pictures)
    #[must_use]
    pub const fn keeps(self) -> bool {
        !self.swap && !self.across && !self.down
    }

    /// 元の絵の大きさから、向きを変えた絵の大きさ (逆も同じ)。
    ///
    /// # 契約
    /// - 後: 縦と横を入れ替える向きなら入れ替えた大きさ @kani(turned_rectangles_show_the_same_pixels)
    #[must_use]
    pub const fn size(self, size: Size) -> Size {
        if self.swap { Size { width: size.height, height: size.width } } else { size }
    }

    /// 向きを変えた絵の矩形が見せる、大きさ `source` の元の絵の矩形。
    ///
    /// # 契約
    /// - 拒む: 矩形が向きを変えた絵からはみ出せば `None` @kani(turned_rectangles_show_the_same_pixels)
    /// - 後: 元の絵に収まり、大きさは縦横を入れ替えた矩形 @kani(turned_rectangles_show_the_same_pixels)
    #[must_use]
    pub fn source(self, source: Size, shown: Rect) -> Option<Rect> {
        let (x, y) = if self.swap { (shown.y, shown.x) } else { (shown.x, shown.y) };
        let size = self.size(shown.size);
        Some(Rect { x: mirrored(self.across, source.width, x, size.width)?, y: mirrored(self.down, source.height, y, size.height)?, size })
    }

    /// 詰めた行の元の画素 `source` (大きさ `size`) の向きを変えて、詰めた行の画素にする。
    ///
    /// # 契約
    /// - 後: 画素 (x, y) は元の [`Turn::source`] の画素 (下の 4 ビットの左右反転を除く) @test(turns_match_the_measured_pictures)
    /// - 後: 8 ビット未満の画素を縦横そのまま返すとき、行は元のバイトのまま (端数のビットも残る)。左右反転は端数のビットを 0 にする @test(narrow_turns_match_windows)
    /// - 後: 4 ビットの左右反転は端数のビットを元の行のまま残し、画素の組の数 (幅の半分) が奇数なら真ん中の組は元のバイトのまま @test(narrow_turns_match_windows)
    #[must_use]
    pub fn pixels(self, format: Format, size: Size, source: &[u8]) -> Vec<u8> {
        match format.bits() {
            8 => self.cells::<1>(size, source),
            16 => self.cells::<2>(size, source),
            24 => self.cells::<3>(size, source),
            32 => self.cells::<4>(size, source),
            48 => self.cells::<6>(size, source),
            64 => self.cells::<8>(size, source),
            bits if !self.swap => self.lines(bits, size.width, source),
            bits => {
                // 8 ビット未満の画素は、1 バイトずつに広げて向きを変え、詰め直す。
                let turned = self.cells::<1>(size, &spread(bits, size.width, source));
                pack(bits, self.size(size).width, &turned)
            }
        }
    }

    /// 8 ビット未満の画素の、縦横を入れ替えない向きの変換。Windows は行のバイトをそのまま写してから、左右反転を行の中で行う。
    ///
    /// # 契約
    /// - 後: 行の数と行の長さは元と同じ @test(narrow_turns_match_windows)
    fn lines(self, bits: u8, width: u32, source: &[u8]) -> Vec<u8> {
        let row = index(width).saturating_mul(usize::from(bits)).div_ceil(8).max(1);
        let turned = |line: &[u8]| if self.across { mirrored_line(bits, width, line) } else { line.to_vec() };
        if self.down { source.chunks(row).rev().flat_map(turned).collect() } else { source.chunks(row).flat_map(turned).collect() }
    }

    /// `N` バイトの画素の向きを変える。
    ///
    /// # 契約
    /// - 後: 画素 (x, y) は元の [`Turn::source`] の画素 @test(turns_match_the_measured_pictures)
    fn cells<const N: usize>(self, size: Size, source: &[u8]) -> Vec<u8> {
        let (width, height) = (index(size.width), index(size.height));
        let (cells, _) = source.as_chunks::<N>();
        let shown = self.size(size);
        let mut out = Vec::with_capacity(source.len());
        for y in 0..index(shown.height) {
            for x in 0..index(shown.width) {
                let (column, row) = if self.swap { (y, x) } else { (x, y) };
                let column = if self.across { width.saturating_sub(column).saturating_sub(1) } else { column };
                let row = if self.down { height.saturating_sub(row).saturating_sub(1) } else { row };
                let cell = cells.get(row.wrapping_mul(width).wrapping_add(column)).copied().absent(Absent::PastEnd, [0; N]);
                out.extend_from_slice(&cell);
            }
        }
        out
    }
}

/// 番目は 32 ビット以上 (wasm32 と 64 ビットのホスト)。[`index`] は値を変えない。
const _: () = assert!(usize::BITS >= u32::BITS, "番目が 32 ビットより狭い");

/// 画素の数を番目にする。
///
/// # 契約
/// - 後: 同じ数 @test(turns_match_the_measured_pictures) @kani(counts_become_indices)
pub(crate) fn index(count: u32) -> usize {
    let [a, b, c, d] = count.to_le_bytes();
    usize::from(u16::from_le_bytes([c, d])).wrapping_shl(16) | usize::from(u16::from_le_bytes([a, b]))
}
