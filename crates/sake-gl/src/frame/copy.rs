//! 面の画素を面の別の所へ写す (glCopyPixels、kikizake の opengl の other-calls-*・copy-*、Windows 実機)。

use crate::frame::read::Stretch;
use sake_geom::Size;
use sake_geom::Point;
use sake_num::{Absent, OrAbsent};
use crate::frame::draw::{Brush, Paint, Stamp, stencil_byte};
use crate::error::GlError;
use crate::frame::Plane;
use crate::frame::blit::Read;
use crate::format::Depth;
use crate::frame::cells::largest;
use crate::frame::{Frame, depth_value, indexed, read_plane};
use crate::image::Element;
use crate::maps::Maps;
use crate::names::gl_enum;
use crate::number::{index, narrow, truncated, word};
use crate::frame::read::Overlap;
use crate::state::{Area, Groups};
use crate::texture::cloth::Cloth;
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

/// 色の面の画素 `place` の、状態 `groups` の画素の変え方 `change` で変えた色。
///
/// # 契約
/// - 後: 面の三つの色と、`alpha` のアルファ @test(copies_read_before_they_write)
fn shown_color(frame: &Frame, plane: Plane, change: Change<'_>, place: usize, alpha: f64) -> [f32; 4] {
    let unit = |value: u8, most: u8| f64::from(value) / f64::from(most);
    let channels = frame.channels();
    let raw = frame.pixels(plane).get(place).copied().absent(Absent::PastEnd, 0);
    let ([red, green, blue], [red_bits, green_bits, blue_bits]) = (channels.unpack(raw), channels.bits());
    change.color([unit(red, largest(red_bits)), unit(green, largest(green_bits)), unit(blue, largest(blue_bits)), alpha]).map(narrow)
}

/// 面 `frame` の、左から `x`、下から `y` の画素からの `width` 個の、テクスチャの色 (glCopyTexImage)。
///
/// # 契約
/// - 後: 画素の変え方を通した色。面のアルファは読まずに 1。番号の面は番号の表を引く。面の外の画素は 0 @test(windows_become_texels) @test(sake::guests gltexel::the_default_host_matches_windows)
#[must_use]
pub fn window_colors(frame: &Frame, groups: &Groups, maps: &Maps, Point { x, y }: Point<i32>, width: u32) -> Vec<[f32; 4]> {
    let change = Change { transfer: &groups.transfer, maps };
    let (columns, rows) = (Overlap::new(Stretch { origin: x, size: width }, frame.width), Overlap::new(Stretch { origin: y, size: 1 }, frame.height));
    let mut colors = vec![[0.0; 4]; index(width)];
    if rows.count != 0 {
        let places = frame.row(rows.window, columns.window, columns.window.saturating_add(columns.count));
        for (color, place) in colors.iter_mut().skip(index(columns.image)).zip(places) {
            *color = if indexed(frame.format()) { change.color_of_index(f64::from(frame.index_at(read_plane(groups.read), place))) } else { shown_color(frame, read_plane(groups.read), change, place, 1.0) };
        }
    }
    colors
}

/// 面 `frame` の範囲 `area` の、下の行からのテクスチャの色。
///
/// # 契約
/// - 後: 行ごとの [`window_colors`] @test(sake-gl frame::copy::random::window_rows_go_from_the_bottom) @test(sake::guests gltexel::the_default_host_matches_windows)
#[must_use]
pub fn window_rows(frame: &Frame, groups: &Groups, maps: &Maps, area: Area) -> Vec<Vec<[f32; 4]>> {
    (0..area.height).map(|row| window_colors(frame, groups, maps, Point { x: area.x, y: area.y.saturating_add_unsigned(row) }, area.width)).collect()
}

impl Copy {
    /// glCopyPixels の引数を確かめる。
    ///
    /// # 契約
    /// - 拒む: 負の大きさは [`GlError::InvalidValue`]、知らない面は [`GlError::InvalidEnum`]
    /// - 後: 引数の矩形 @test(copies_are_checked)
    pub fn new(Point { x, y }: Point<i32>, Size { width, height }: Size<i32>, source: u32) -> Result<Copy, GlError> {
        let size = |value: i32| u32::try_from(value).map_err(|_| GlError::InvalidValue);
        let (width, height) = (size(width)?, size(height)?);
        Ok(Copy { x, y, width, height, source: Source::new(source).ok_or(GlError::InvalidEnum)? })
    }

    /// 写す行を、読む順に、一度に読む組に分けたもの。
    ///
    /// # 契約
    /// - 後: 縦に縮めて裏返すときは、動かない行から上と下へ一行ずつの組。他は全てが一つの組 @test(shrinking_flips_read_from_the_middle)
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

    /// 面 `frame` へ、状態 `groups` と表 `maps` で、`cloths` を貼って写す。`from` があればその面から、無ければ `frame` から読む。
    ///
    /// # 契約
    /// - 後: 矩形の、面の中の画素を、ラスタの位置に画像として描く。使えない位置なら何も変えない @test(copies_read_before_they_write)
    pub fn run(&self, from: Option<Read<'_>>, frame: &mut Frame, groups: &Groups, maps: &Maps, cloths: &[Cloth<'_>]) {
        let raster = groups.current.raster;
        let zoom = groups.transfer.zoom;
        if !raster.valid {
            return;
        }
        let Size { width, height } = match from {
            Some(read) => read.frame.size(),
            None => frame.size(),
        };
        let (columns, rows) = (Overlap::new(Stretch { origin: self.x, size: self.width }, width), Overlap::new(Stretch { origin: self.y, size: self.height }, height));
        let [_, y, _] = raster.window(frame.height);
        let [shown, ..] = raster.shown(frame.height);
        // GDI Generic は、横の位置には読める単精度の座標を使う。
        let stamp = Stamp::new([f64::from(shown), y], zoom, false, crate::frame::pen::writable(frame, groups));
        let [_, zoom_y] = zoom;
        for batch in self.batches(y, f64::from(zoom_y), rows) {
            let read = from.absent(Absent::Unset, Read { frame, color: Some(read_plane(groups.read)) });
            let taken: Vec<_> = batch.iter().map(|row| (*row, self.taken(read, groups, maps, *row, columns))).collect();
            let mut brush = Brush::new(frame, groups, cloths.iter().cloned().collect());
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
    fn taken(&self, Read { frame, color }: Read<'_>, groups: &Groups, maps: &Maps, row: u32, columns: Overlap) -> Vec<Paint> {
        let change = Change { transfer: &groups.transfer, maps };
        let plane = color.absent(Absent::Unset, Plane::Front);
        frame.row(row, columns.window, columns.window.saturating_add(columns.count)).map(|place| match self.source {
            Source::Stencil => Paint::Stencil(stencil_byte(change.stencil(f64::from(frame.stencil_at(place))))),
            Source::Depth => {
                // 奥行きは下の 32 ビットだけを、2 の 32 乗で割った単精度の画像の要素として読む (16 ビットの面では上に置く)。
                let low = frame.depth_at(place) & u64::from(u32::MAX);
                let value = match frame.format().depth {
                    Depth::Bits32 => depth_value(low, Depth::Bits32),
                    Depth::Bits16 => depth_value(low << 16, Depth::Bits32),
                    unorm @ (Depth::Unorm16 | Depth::Unorm24) => depth_value(low, unorm),
                };
                Paint::Depth(Element::Float.depth(value.to_le_bytes(), groups.transfer.depth))
            }
            Source::Color => {
                Paint::Color(if indexed(frame.format()) {
                    [narrow(change.index(f64::from(frame.index_at(plane, place)))), 0.0, 0.0, 0.0]
                } else {
                    shown_color(frame, plane, change, place, frame.alpha_at(place).map(|alpha| f64::from(alpha) / f64::from(u8::MAX)).absent(Absent::NotFound, 1.0))
                })
            }
        }).collect()
    }
}

#[cfg(test)]
mod tests {
    use crate::frame::Plane;
    use crate::frame::read::Stretch;
    use sake_geom::Point;
    use crate::frame::scene;
    use sake_geom::Size;
    use super::{Copy, Source, window_colors};
    use crate::error::GlError;
    use crate::format::Number;
    use crate::maps::Maps;
    use crate::frame::read::Overlap;
    use crate::raster::Raster;
    

    #[test]
    fn copies_are_checked() {
        assert_eq!(Copy::new(Point { x: 0, y: 0 }, Size { width: -1, height: 1 }, 0), Err(GlError::InvalidValue));
        assert_eq!(Copy::new(Point { x: 0, y: 0 }, Size { width: 1, height: 1 }, 0x1803), Err(GlError::InvalidEnum));
        assert_eq!(Copy::new(Point { x: 0, y: 0 }, Size { width: 1, height: 1 }, 0x1802).map(|copy| copy.source), Ok(Source::Stencil));
    }

    #[test]
    fn shrinking_flips_read_from_the_middle() {
        let copy = Copy::new(Point { x: 0, y: 0 }, Size { width: 1, height: 6 }, 0x1800).unwrap();
        let rows = Overlap::new(Stretch { origin: 0, size: 6 }, 16);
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
        let (mut frame, mut groups) = scene(format, Size { width: 4, height: 1 });
        frame.line_mut(Plane::Front, 0).copy_from_slice(&[1, 2, 3, 4]);
        groups.current.raster = Raster::at([1.0, 0.0, 0.0], 1.0, 1);
        Copy::new(Point { x: -1, y: 0 }, Size { width: 4, height: 9 }, 0x1800).unwrap().run(None, &mut frame, &groups, &Maps::default(), &[]);
        // 窓の外の列 -1 の分だけ右から写る。
        assert_eq!(frame.line(Plane::Front, 0), [1, 2, 1, 2]);
        groups.current.raster.valid = false;
        Copy::new(Point { x: 1, y: 0 }, Size { width: 1, height: 1 }, 0x1800).unwrap().run(None, &mut frame, &groups, &Maps::default(), &[]);
        assert_eq!(frame.line(Plane::Front, 0), [1, 2, 1, 2]);
    }

    #[test]
    fn windows_become_texels() {
        let format = Number::new(1).unwrap().format();
        let (mut frame, groups) = scene(format, Size { width: 2, height: 1 });
        frame.line_mut(Plane::Front, 0).copy_from_slice(&[0xff, 0]);
        // 窓の外の列は 0。アルファの無い面のアルファは 1。
        assert_eq!(window_colors(&frame, &groups, &Maps::default(), Point { x: -1, y: 0 }, 4), [[0.0; 4], [0.0, 0.0, 1.0, 1.0], [0.0, 0.0, 0.0, 1.0], [0.0; 4]]);
        assert_eq!(window_colors(&frame, &groups, &Maps::default(), Point { x: 0, y: 1 }, 2), [[0.0; 4]; 2]);
    }
}

#[cfg(test)]
/// 乱数の入力で性質を確かめる。
mod random {
    use sake_geom::Point;
    use sake_geom::Size;
    use proptest::prelude::*;

    use super::window_colors;
    use crate::format::Number;
    use crate::frame::{Frame, Plane};
    use crate::maps::Maps;
    use crate::state::{Area, Groups};

    proptest! {
        #[test]
        fn window_rows_go_from_the_bottom(pixel in any::<u32>(), x in -6i32..6, y in -6i32..6, width in 0u32..6, height in 0u32..6) {
            let format = Number::new(1).unwrap().format();
            let mut frame = Frame::new(format, Size { width: 4, height: 4 });
            for plane in [Plane::Front, Plane::Back] {
                frame.line_mut(plane, 1).fill(pixel);
            }
            let (groups, maps) = (Groups::new(format, Size { width: 4, height: 4 }), Maps::default());
            let rows = super::window_rows(&frame, &groups, &maps, Area { x, y, width, height });
            prop_assert_eq!(rows.len(), usize::try_from(height).unwrap());
            for (up, colors) in (y..).zip(rows) {
                prop_assert_eq!(colors, window_colors(&frame, &groups, &maps, Point { x, y: up }, width));
            }
        }

        /// 面の外の画素は 0、内の画素はアルファが 1。
        #[test]
        fn windows_are_zero_outside_the_surface(pixel in any::<u32>(), x in -12i32..12, y in -12i32..12, width in 0u32..12) {
            let format = Number::new(1).unwrap().format();
            let mut frame = Frame::new(format, Size { width: 4, height: 4 });
            for plane in [Plane::Front, Plane::Back] {
                frame.pixels_mut(plane).fill(pixel);
            }
            let colors = window_colors(&frame, &Groups::new(format, Size { width: 4, height: 4 }), &Maps::default(), Point { x, y }, width);
            prop_assert_eq!(colors.len(), usize::try_from(width).unwrap());
            for (at, color) in (x..).zip(colors) {
                let inside = (0..4).contains(&at) && (0..4).contains(&y);
                prop_assert_eq!(color[3], if inside { 1.0 } else { 0.0 });
                prop_assert!(inside || color == [0.0; 4]);
            }
        }
    }
}
