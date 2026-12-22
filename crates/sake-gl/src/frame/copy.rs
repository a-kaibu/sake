//! 面の画素を面の別の所へ写す (glCopyPixels、kikizake の opengl の other-calls-*・copy-*、Windows 実機)。

use crate::frame::draw::{Brush, Paint, Stamp, stencil_byte};
use crate::error::GlError;
use crate::format::Depth;
use crate::frame::cells::largest;
use crate::frame::{Frame, depth_value, indexed, read_plane};
use crate::image::Element;
use crate::maps::Maps;
use crate::names::gl_enum;
use crate::number::{narrow, truncated, word};
use crate::frame::read::Overlap;
use crate::state::Groups;
use crate::transfer::Change;

gl_enum! {
    /// 写す面。
    Source {
        /// 色。
        Color = 0x1800,
        /// 奥行き。
        Depth = 0x1801,
        /// ステンシル。
        Stencil = 0x1802,
    }
}

/// 写す矩形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Copy {
    /// 左。
    x: i32,
    /// 下。
    y: i32,
    /// 幅。
    width: u32,
    /// 高さ。
    height: u32,
    /// 面。
    source: Source,
}

impl Copy {
    /// glCopyPixels の引数を確かめる。
    ///
    /// # 契約
    /// - 拒む: 負の大きさは [`GlError::InvalidValue`]、知らない面は [`GlError::InvalidEnum`]
    /// - 後: 引数の矩形 @test(copies_are_checked)
    ///
    /// 篩型で絞らない: ゲストの渡すどの値でも (外は拒む)
    #[flux_rs::spec(fn([i32; 4], u32) -> Result<Copy, GlError>)]
    pub fn new([x, y, width, height]: [i32; 4], source: u32) -> Result<Copy, GlError> {
        let size = |value: i32| u32::try_from(value).map_err(|_| GlError::InvalidValue);
        let (width, height) = (size(width)?, size(height)?);
        Ok(Copy { x, y, width, height, source: Source::new(source).ok_or(GlError::InvalidEnum)? })
    }

    /// 写す行を、読む順に、一度に読む組に分けたもの。
    ///
    /// # 契約
    /// - 後: 縦に縮めて裏返すときは、動かない行から上と下へ一行ずつの組。他は全てが一つの組 @test(shrinking_flips_read_from_the_middle)
    ///
    /// 篩型で絞らない: どの位置と倍率でも
    #[flux_rs::spec(fn(&Self, f64, f64, Overlap) -> Vec<Vec<u32>>)]
    fn batches(&self, bottom: f64, zoom: f64, rows: Overlap) -> Vec<Vec<u32>> {
        let (start, end) = (rows.window, rows.window.saturating_add(rows.count));
        if zoom >= 0.0 || zoom <= -1.0 {
            return vec![(start..end).collect()];
        }
        // 縮めて裏返すと、二つの続きが動かない点から離れていく。一段の両方の行を、どちらかを書く前に読む。
        let first = f64::from(self.y);
        let pivot = truncated(narrow(((bottom - first - 0.5) / (1.0 - zoom)).ceil()));
        let middle = i64::from(self.y).saturating_add(i64::from(pivot)).clamp(i64::from(start), i64::from(end));
        let middle = word(middle.unsigned_abs());
        let mut down = (start..middle).rev();
        let mut up = middle..end;
        let mut batches = Vec::new();
        let landed = i64::from(truncated(narrow(((f64::from(middle) - bottom + 0.5) / zoom).floor())));
        if landed != i64::from(middle).saturating_sub(i64::from(self.y)).saturating_sub(1) && let Some(row) = down.next() {
            batches.push(vec![row]);
        }
        loop {
            let pair: Vec<_> = down.next().into_iter().chain(up.next()).collect();
            if pair.is_empty() {
                return batches;
            }
            batches.push(pair);
        }
    }

    /// 面 `frame` の中で、状態 `groups` と表 `maps` で写す。
    ///
    /// # 契約
    /// - 後: 矩形の、面の中の画素を、ラスタの位置に画像として描く。使えない位置なら何も変えない @test(copies_read_before_they_write)
    /// - 変える: frame
    pub fn run(&self, frame: &mut Frame, groups: &Groups, maps: &Maps) {
        let raster = groups.current.raster;
        let zoom = groups.transfer.zoom;
        if !raster.valid {
            return;
        }
        let Frame { width, height, .. } = *frame;
        let (columns, rows) = (Overlap::new(self.x, self.width, width), Overlap::new(self.y, self.height, height));
        let [x, y, _] = raster.window(height);
        let [shown, ..] = raster.shown(height);
        let left = if zoom == [1.0, 1.0] { x } else { f64::from(shown) };
        let stamp = Stamp::new([left, y], zoom, false, crate::frame::pen::writable(frame, groups));
        let [_, zoom_y] = zoom;
        for batch in self.batches(y, f64::from(zoom_y), rows) {
            let taken: Vec<_> = batch.iter().map(|row| (*row, self.taken(frame, groups, maps, *row, columns))).collect();
            let mut brush = Brush::new(frame, groups);
            for (row, paints) in taken {
                let at = rows.image.saturating_add(row.saturating_sub(rows.window));
                brush.row(&stamp, columns.image, &paints, stamp.up.cells(at));
            }
        }
    }

    /// 窓の行 `row` の列 `columns` の画素の描くもの。
    ///
    /// # 契約
    /// - 後: 左からの画素の、変えた値 @test(copies_read_before_they_write)
    ///
    /// 篩型で絞らない: 行と列は [`Overlap`] が窓の中にする
    #[flux_rs::spec(fn(&Self, &Frame, &Groups, &Maps, u32, Overlap) -> Vec<Paint>)]
    fn taken(&self, frame: &Frame, groups: &Groups, maps: &Maps, row: u32, columns: Overlap) -> Vec<Paint> {
        let change = Change { transfer: &groups.transfer, maps };
        let channels = frame.channels();
        let pixels = frame.pixels(read_plane(groups.read));
        let unit = |value: u8, most: u8| f64::from(value) / f64::from(most);
        frame.row(row, columns.window, columns.window.saturating_add(columns.count)).map(|place| match self.source {
            Source::Stencil => Paint::Stencil(stencil_byte(change.stencil(f64::from(frame.stencil_at(place))))),
            Source::Depth => {
                // 奥行きは下の 32 ビットだけを、2 の 32 乗で割った単精度の画像の要素として読む (16 ビットの面では上に置く)。
                let low = frame.depth_at(place) & u64::from(u32::MAX);
                let value = depth_value(if matches!(frame.format().depth, Depth::Bits16) { low << 16 } else { low }, Depth::Bits32);
                Paint::Depth(Element::Float.depth(value.to_le_bytes(), groups.transfer.depth))
            }
            Source::Color => {
                if indexed(frame.format()) {
                    return Paint::Color([narrow(change.index(f64::from(frame.index_at(read_plane(groups.read), place)))), 0.0, 0.0, 0.0]);
                }
                let raw = pixels.get(place).copied().unwrap_or(0);
                let ([red, green, blue], [red_bits, green_bits, blue_bits]) = (channels.unpack(raw), channels.bits());
                let alpha = frame.alpha_at(place).map_or(1.0, |alpha| unit(alpha, u8::MAX));
                Paint::Color(change.color([unit(red, largest(red_bits)), unit(green, largest(green_bits)), unit(blue, largest(blue_bits)), alpha]).map(narrow))
            }
        }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::{Copy, Source};
    use crate::error::GlError;
    use crate::format::Number;
    use crate::frame::{Frame, Plane};
    use crate::maps::Maps;
    use crate::frame::read::Overlap;
    use crate::raster::Raster;
    use crate::state::Groups;

    #[test]
    fn copies_are_checked() {
        assert_eq!(Copy::new([0, 0, -1, 1], 0), Err(GlError::InvalidValue));
        assert_eq!(Copy::new([0, 0, 1, 1], 0x1803), Err(GlError::InvalidEnum));
        assert_eq!(Copy::new([0, 0, 1, 1], 0x1802).map(|copy| copy.source), Ok(Source::Stencil));
    }

    #[test]
    fn shrinking_flips_read_from_the_middle() {
        let copy = Copy::new([0, 0, 1, 6], 0x1800).unwrap();
        let rows = Overlap::new(0, 6, 16);
        assert_eq!(copy.batches(3.0, 1.0, rows), [[0, 1, 2, 3, 4, 5]]);
        let batches = copy.batches(3.0, -0.5, rows);
        let mut all = batches.concat();
        all.sort_unstable();
        assert_eq!(all, [0, 1, 2, 3, 4, 5]);
        assert!(batches.iter().all(|batch| batch.len() <= 2));
    }

    #[test]
    fn copies_read_before_they_write() {
        let format = Number::new(1).unwrap().format();
        let (mut frame, mut groups) = (Frame::new(format, 4, 1), Groups::new(format, 4, 1));
        frame.line_mut(Plane::Front, 0).copy_from_slice(&[1, 2, 3, 4]);
        groups.current.raster = Raster::at([1.0, 0.0, 0.0], 1.0, 1);
        Copy::new([-1, 0, 4, 9], 0x1800).unwrap().run(&mut frame, &groups, &Maps::default());
        // 窓の外の列 -1 の分だけ右から写る。
        assert_eq!(frame.line(Plane::Front, 0), [1, 2, 1, 2]);
        groups.current.raster.valid = false;
        Copy::new([1, 0, 1, 1], 0x1800).unwrap().run(&mut frame, &groups, &Maps::default());
        assert_eq!(frame.line(Plane::Front, 0), [1, 2, 1, 2]);
    }
}
