//! 絵の中の場所: 大きさ・矩形・行の一部の写し・向きの変換。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_num::{Absent, AtLeastOne as _, OrAbsent as _};
use sake_save::Save;
use crate::Format;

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

/// 行の中の、続いた列。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Columns {
    /// 始めの列。
    pub x: u32,
    /// 列の数。
    pub width: u32,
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
    ///
    /// 篩型で絞らない: 位置はどの値でも (はみ出せば拒む)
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
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[must_use]
    pub const fn holds(self, rect: Rect) -> bool {
        // 右端 = x + 幅 が桁あふれしないよう、残りの幅と比べる。
        rect.x <= self.width && rect.size.width <= self.width.wrapping_sub(rect.x) && rect.y <= self.height && rect.size.height <= self.height.wrapping_sub(rect.y)
    }

    /// 絵全体の矩形。
    ///
    /// # 契約
    /// - 後: 左上が 0 の、この大きさの矩形 @test(turns_match_the_measured_pictures)
    ///
    /// 篩型で絞らない: 大きさはどの値でも
    #[must_use]
    pub const fn full(self) -> Rect {
        Rect { x: 0, y: 0, size: self }
    }

    /// 幅も高さも `other` 以上か。
    ///
    /// # 契約
    /// - 後: `other` の絵が収まれば真 @kani(jpegs_shrink_by_halves)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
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
///
/// 篩型で絞らない: 位置はどの値でも (はみ出せば拒む)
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
    ///
    /// 篩型で絞らない: 全ての語を受ける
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
    ///
    /// 篩型で絞らない: 向きの値だけ
    #[must_use]
    pub const fn swaps(self) -> bool {
        self.swap
    }

    /// 元の絵の横を裏返すか (縦と横を入れ替えた後の横)。
    ///
    /// # 契約
    /// - 後: 元の絵の横の位置を右端から数えるなら真 @kani(turned_rectangles_show_the_same_pixels)
    ///
    /// 篩型で絞らない: 向きの値だけ
    #[must_use]
    pub const fn across(self) -> bool {
        self.across
    }

    /// 元の絵の縦を裏返すか (縦と横を入れ替えた後の縦)。
    ///
    /// # 契約
    /// - 後: 元の絵の縦の位置を下端から数えるなら真 @kani(turned_rectangles_show_the_same_pixels)
    ///
    /// 篩型で絞らない: 向きの値だけ
    #[must_use]
    pub const fn down(self) -> bool {
        self.down
    }

    /// 何も変えない向きか。
    ///
    /// # 契約
    /// - 後: 回さず裏返しもしなければ真 @test(turns_match_the_measured_pictures)
    ///
    /// 篩型で絞らない: 向きの値だけ
    #[must_use]
    pub const fn keeps(self) -> bool {
        !self.swap && !self.across && !self.down
    }

    /// 元の絵の大きさから、向きを変えた絵の大きさ (逆も同じ)。
    ///
    /// # 契約
    /// - 後: 縦と横を入れ替える向きなら入れ替えた大きさ @kani(turned_rectangles_show_the_same_pixels)
    ///
    /// 篩型で絞らない: 大きさはどの値でも
    #[must_use]
    pub const fn size(self, size: Size) -> Size {
        if self.swap { Size { width: size.height, height: size.width } } else { size }
    }

    /// 向きを変えた絵の矩形が見せる、大きさ `source` の元の絵の矩形。
    ///
    /// # 契約
    /// - 拒む: 矩形が向きを変えた絵からはみ出せば `None` @kani(turned_rectangles_show_the_same_pixels)
    /// - 後: 元の絵に収まり、大きさは縦横を入れ替えた矩形 @kani(turned_rectangles_show_the_same_pixels)
    ///
    /// 篩型で絞らない: 位置はどの値でも (はみ出せば拒む)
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
    ///
    /// 篩型で絞らない: 大きさはどの値でも (足りない画素は 0)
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
    ///
    /// 篩型で絞らない: 幅とビット数はどの値でも
    fn lines(self, bits: u8, width: u32, source: &[u8]) -> Vec<u8> {
        let row = index(width).saturating_mul(usize::from(bits)).div_ceil(8).max(1);
        let turned = |line: &[u8]| if self.across { mirrored_line(bits, width, line) } else { line.to_vec() };
        if self.down { source.chunks(row).rev().flat_map(turned).collect() } else { source.chunks(row).flat_map(turned).collect() }
    }

    /// `N` バイトの画素の向きを変える。
    ///
    /// # 契約
    /// - 後: 画素 (x, y) は元の [`Turn::source`] の画素 @test(turns_match_the_measured_pictures)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (足りない画素は 0)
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

/// 8 ビット未満の画素の 1 行の左右反転。
///
/// Windows の 4 ビットの反転は、端数の半分のバイトを元の行のまま残し、2 画素の組の数 (幅の半分) が奇数なら
/// 真ん中の組を書き換えない。1 ビットと 2 ビットは端数のビットを 0 にする。
///
/// # 契約
/// - 後: 長さは `line` と同じ @test(narrow_turns_match_windows)
///
/// 篩型で絞らない: 幅とビット数はどの値でも
fn mirrored_line(bits: u8, width: u32, line: &[u8]) -> Vec<u8> {
    let mut cells = spread(bits, width, line);
    cells.reverse();
    let mut out = pack(bits, width, &cells);
    if bits == 4 {
        if width % 2 == 1
            && let (Some(last), Some(&old)) = (out.last_mut(), line.last())
        {
            *last |= old & 0x0f;
        }
        let pairs = index(width / 2);
        if pairs % 2 == 1
            && let (Some(middle), Some(&old)) = (out.get_mut(pairs / 2), line.get(pairs / 2))
        {
            *middle = old;
        }
    }
    out
}

/// 番目は 32 ビット以上 (wasm32 と 64 ビットのホスト)。[`index`] は値を変えない。
const _: () = assert!(usize::BITS >= u32::BITS, "番目が 32 ビットより狭い");

/// 画素の数を番目にする。
///
/// # 契約
/// - 後: 同じ数 @test(turns_match_the_measured_pictures) @kani(counts_become_indices)
///
/// 篩型で絞らない: 全ての値を受ける
pub(crate) fn index(count: u32) -> usize {
    let [a, b, c, d] = count.to_le_bytes();
    usize::from(u16::from_le_bytes([c, d])).wrapping_shl(16) | usize::from(u16::from_le_bytes([a, b]))
}

/// 詰めた 8 ビット未満の画素を、1 バイトに一つずつ広げる。
///
/// # 契約
/// - 後: 行ごとに `width` 個の値 @test(turns_match_the_measured_pictures)
///
/// 篩型で絞らない: ビット数はどの値でも (8 を超えれば 8 とみなす)
fn spread(bits: u8, width: u32, source: &[u8]) -> Vec<u8> {
    let bits = u32::from(bits.clamp(1, 8));
    let row = index(width).wrapping_mul(index(bits)).div_ceil(8).max(1);
    let mask = u8::MAX.unbounded_shr(8_u32.wrapping_sub(bits));
    let mut out = Vec::new();
    for line in source.chunks(row) {
        let end = out.len().saturating_add(index(width));
        for &byte in line {
            let mut byte = byte;
            for _ in 0..8 / bits.at_least_one() {
                byte = byte.rotate_left(bits);
                if out.len() < end {
                    out.push(byte & mask);
                }
            }
        }
    }
    out
}

/// 1 バイトに一つずつの画素を詰める。
///
/// # 契約
/// - 後: 行ごとに詰めた画素。端数のビットは 0 @test(turns_match_the_measured_pictures)
///
/// 篩型で絞らない: ビット数はどの値でも (8 を超えれば 8 とみなす)
fn pack(bits: u8, width: u32, source: &[u8]) -> Vec<u8> {
    let bits = u32::from(bits.clamp(1, 8));
    let per = 8 / bits.at_least_one();
    let mut out = Vec::new();
    for line in source.chunks(index(width).max(1)) {
        for group in line.chunks(index(per)) {
            let mut byte = 0_u8;
            for at in 0..index(per) {
                byte = byte.unbounded_shl(bits) | group.get(at).copied().absent(Absent::PastEnd, 0);
            }
            out.push(byte);
        }
    }
    out
}

/// 詰めた一行 `source` の `x` 番目の画素から、`target` の先頭へ `width` 個の画素を写す。
///
/// 始まりがバイトの境目なら、端数のビットも含むバイトをそのまま写す。境目でなければ、`target` の端数のビットは変えない。
///
/// # 契約
/// - 拒む: `source` か `target` が足りなければ `None`
/// - 後: 画素の写し @test(rows_copy_from_any_pixel) @kani(shifted_bytes_join_their_neighbors)
/// - 変える: target
/// - 失敗: 何も変えない @test(short_rows_are_refused)
///
/// 篩型で絞らない: 位置はどの値でも (足りなければ拒む)
#[must_use]
#[flux_rs::spec(fn(Format, &[u8], Columns, &mut [u8]) -> Option<()>)]
pub fn copy_row(format: Format, source: &[u8], Columns { x, width }: Columns, target: &mut [u8]) -> Option<()> {
    let first = u64::from(x).wrapping_mul(u64::from(format.bits()));
    let bytes = usize::try_from(format.row_bytes(width)).ok()?;
    let source = source.get(usize::try_from(first / 8).ok()?..)?;
    let target = target.get_mut(..bytes)?;
    let shift = u32::try_from(first % 8).ok()?;
    if shift == 0 {
        target.copy_from_slice(source.get(..bytes)?);
        return Some(());
    }
    // 読むのは、最後の画素の入るバイトまで。
    let read = usize::try_from(u64::from(width).wrapping_mul(u64::from(format.bits())).wrapping_add(u64::from(shift)).div_ceil(8)).ok()?;
    let source = source.get(..read)?;
    let last_bits = last_mask(format, width);
    let kept = target.last().copied();
    for (at, out) in target.iter_mut().enumerate() {
        *out = joined(source.get(at).copied().absent(Absent::PastEnd, 0), source.get(at.wrapping_add(1)).copied().absent(Absent::PastEnd, 0), shift);
    }
    if let (Some(last), Some(kept)) = (target.last_mut(), kept) {
        *last = (*last & last_bits) | (kept & !last_bits);
    }
    Some(())
}

/// 一行の最後のバイトの、画素の入るビット。
///
/// # 契約
/// - 後: 端数が無ければ 0xff @test(rows_copy_from_any_pixel)
///
/// 篩型で絞らない: 幅はどの値でも
#[must_use]
pub fn last_mask(format: Format, width: u32) -> u8 {
    // 幅の桁あふれは 8 の倍数だけ動かすので、端数は変わらない。
    let bits = width.wrapping_mul(u32::from(format.bits())) % 8;
    if bits == 0 { u8::MAX } else { !u8::MAX.unbounded_shr(bits) }
}

/// 二つのバイトを並べた 16 ビットの、上から `shift` ビット目からの 8 ビット。
///
/// # 契約
/// - 前: `shift` は 8 以下
/// - 後: 上のバイトの残りと下のバイトの頭を継いだ値 @kani(shifted_bytes_join_their_neighbors)
///
/// 篩型で絞らない: 16 以上なら 0
const fn joined(high: u8, low: u8, shift: u32) -> u8 {
    let [out, _] = u16::from_be_bytes([high, low]).unbounded_shl(shift).to_be_bytes();
    out
}

/// 詰めた一行 `source` の先頭から `width` 個の画素を、`target` の `x` 番目の画素から写す ([`copy_row`] の逆)。
///
/// # 契約
/// - 拒む: `source` か `target` が足りなければ `None`
/// - 後: 画素の写し。`target` のほかの画素のビットは変えない @test(rows_paste_at_any_pixel)
/// - 変える: target
/// - 失敗: 何も変えない @test(short_rows_are_refused)
///
/// 篩型で絞らない: 位置はどの値でも (足りなければ拒む)
#[must_use]
#[flux_rs::spec(fn(Format, &[u8], Columns, &mut [u8]) -> Option<()>)]
pub fn paste_row(format: Format, source: &[u8], Columns { x, width }: Columns, target: &mut [u8]) -> Option<()> {
    let first = u64::from(x).wrapping_mul(u64::from(format.bits()));
    let count = u64::from(width).wrapping_mul(u64::from(format.bits()));
    let source = source.get(..usize::try_from(count.div_ceil(8)).ok()?)?;
    let shift = u32::try_from(first % 8).ok()?;
    let touched = usize::try_from(count.wrapping_add(u64::from(shift)).div_ceil(8)).ok()?;
    let target = target.get_mut(usize::try_from(first / 8).ok()?..)?.get_mut(..touched)?;
    // 触れるバイトの、始まりより前のビットと終わりより後のビットを残す。
    let last = shift.wrapping_add(u32::try_from(count % 8).ok()?) % 8;
    let (head, tail) = (u8::MAX.unbounded_shr(shift), if last == 0 { u8::MAX } else { !u8::MAX.unbounded_shr(last) });
    let ends = touched.wrapping_sub(1);
    let mut before = 0_u8;
    for (at, out) in target.iter_mut().enumerate() {
        let next = source.get(at).copied().absent(Absent::PastEnd, 0);
        // 並びを `shift` だけ後ろへずらす: 前のバイトの下のビットと、今のバイトの上のビット。
        let shifted = joined(before, next, 8_u32.wrapping_sub(shift));
        let mask = (if at == 0 { head } else { u8::MAX }) & (if at == ends { tail } else { u8::MAX });
        *out = (shifted & mask) | (*out & !mask);
        before = next;
    }
    Some(())
}
