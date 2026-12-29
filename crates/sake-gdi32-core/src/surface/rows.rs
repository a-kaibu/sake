//! 帯と画素の並びの間で、行の位置を一度だけ計算して読み書きする。

use core::ops::Range;
use sake_geom::Point;

use super::{Band, Depth};

impl Band {
    /// 帯の行 `y` の列 `columns` のバイトの範囲。
    fn row_bytes(self, y: u32, columns: Range<u32>) -> Option<Range<usize>> {
        let last = self.at(columns.end.checked_sub(1)?, y)?;
        let first = self.at(columns.start, y)?;
        let end = last.checked_add(self.layout.depth.bytes())?;
        (first < end).then_some(first..end)
    }

    /// 帯 `bytes` の行 `y` の列 `columns` の生の値を、左から `out` に入れる (前の中身は捨てる)。画素ごとの
    /// [`Band::get`] と同じ値を、行の位置を一度だけ計算して読む。
    ///
    /// # 契約
    /// - 拒む: 空の範囲、帯の外の画素、バイト列が足りなければ `None` @test(rows_are_their_pixels)
    /// - 後: `out` は列ごとの `get` の値の並び @test(rows_are_their_pixels)
    /// - 失敗: 変えうる out — 前の中身は捨て、読めた画素まで入る @test(rows_are_their_pixels)
    #[must_use]
    #[flux_rs::spec(fn(Self, &[u8], u32, Range<u32>, &mut Vec<u32>) -> Option<()>)]
    pub fn read_row(self, bytes: &[u8], y: u32, columns: Range<u32>, out: &mut Vec<u32>) -> Option<()> {
        out.clear();
        self.append_row(bytes, y, columns, out)
    }

    /// 転送先の画素の形式が同じなら、作業用の一行を経由せず画素を後ろへ足せる。
    #[must_use]
    #[flux_rs::spec(fn(Self, &[u8], u32, Range<u32>, &mut Vec<u32>) -> Option<()>)]
    pub(crate) fn append_row(self, bytes: &[u8], y: u32, columns: Range<u32>, out: &mut Vec<u32>) -> Option<()> {
        if self.layout.depth.packed() {
            if columns.is_empty() {
                return None;
            }
            for x in columns {
                out.push(self.get(bytes, Point { x, y })?);
            }
            return Some(());
        }
        let row = bytes.get(self.row_bytes(y, columns)?)?;
        match self.layout.depth {
            Depth::Indexed1 | Depth::Indexed4 | Depth::Indexed8 => out.extend(row.iter().map(|value| u32::from(*value))),
            Depth::Rgb555 | Depth::Rgb565 => out.extend(row.as_chunks::<2>().0.iter().map(|pair| u32::from(u16::from_le_bytes(*pair)))),
            Depth::Rgb24 => out.extend(row.as_chunks::<3>().0.iter().map(|&[blue, green, red]| u32::from_le_bytes([blue, green, red, 0]))),
            Depth::Rgb32 => out.extend(row.as_chunks::<4>().0.iter().map(|quad| u32::from_le_bytes(*quad))),
        }
        Some(())
    }

    /// 帯 `bytes` の行 `y` の列 `left` から右へ `raws` を順に書く。画素ごとの [`Band::put`] と同じ値を、行の位置を
    /// 一度だけ計算して書く。
    ///
    /// # 契約
    /// - 拒む: `raws` が空、帯の外の画素、バイト列が足りなければ `None` @test(rows_are_their_pixels)
    /// - 後: 列ごとに `put` したのと同じバイト @test(rows_are_their_pixels)
    /// - 失敗: 変えうる bytes — バイトの境に揃わない形式は書けた画素まで書く。他の形式は何も書かない @test(rows_are_their_pixels)
    #[must_use]
    #[flux_rs::spec(fn(Self, &mut [u8], Point<u32>, &[u32]) -> Option<()>)]
    pub fn write_row(self, bytes: &mut [u8], from: Point<u32>, raws: &[u32]) -> Option<()> {
        let Point { x: left, y } = from;
        let columns = left..left.checked_add(u32::try_from(raws.len()).ok()?)?;
        if self.layout.depth.packed() {
            if columns.is_empty() {
                return None;
            }
            for (x, raw) in columns.zip(raws) {
                self.put(bytes, Point { x, y }, *raw)?;
            }
            return Some(());
        }
        let row = bytes.get_mut(self.row_bytes(y, columns)?)?;
        match self.layout.depth {
            Depth::Indexed1 | Depth::Indexed4 | Depth::Indexed8 => {
                for (slot, raw) in row.iter_mut().zip(raws) {
                    let [value, ..] = raw.to_le_bytes();
                    *slot = value;
                }
            }
            Depth::Rgb555 | Depth::Rgb565 => {
                for (slot, raw) in row.as_chunks_mut::<2>().0.iter_mut().zip(raws) {
                    let [low, high, ..] = raw.to_le_bytes();
                    *slot = [low, high];
                }
            }
            Depth::Rgb24 => {
                for (slot, raw) in row.as_chunks_mut::<3>().0.iter_mut().zip(raws) {
                    let [blue, green, red, _] = raw.to_le_bytes();
                    *slot = [blue, green, red];
                }
            }
            Depth::Rgb32 => {
                for (slot, raw) in row.as_chunks_mut::<4>().0.iter_mut().zip(raws) {
                    *slot = raw.to_le_bytes();
                }
            }
        }
        Some(())
    }
}
