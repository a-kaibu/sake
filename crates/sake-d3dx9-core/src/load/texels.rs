//! 読み込む元の画素の並びと、そこから書く先の画素を作る関数。

use super::*;

/// 読み込む元か書く先の画素の並び。
#[derive(Clone, Copy, Debug)]
pub struct Image<'a> {
    /// 形式。
    pub format: Format,
    /// 幅。
    pub width: u32,
    /// 高さ。
    pub height: u32,
    /// 行の始まりの間のバイト数。
    pub pitch: u32,
    /// 画素。
    pub bytes: &'a [u8],
}

/// 色を読める画素の並び。
pub(super) trait Texels {
    /// 大きさ。
    fn cells(&self) -> Cells;
    /// 色抜きをした `at` の画素。並びの外なら `None`。
    fn texel(&self, at: At, key: u32) -> Option<[f32; 4]>;
}

/// 画素の位置。
#[derive(Clone, Copy, Debug)]
pub struct At {
    /// 横。
    pub x: u32,
    /// 縦。
    pub y: u32,
    /// 奥行きの面。
    pub z: u32,
}

/// 大きさと奥行き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cells {
    /// 面の大きさ。
    pub size: Size<u32>,
    /// 奥行き。
    pub depth: u32,
}

impl Cells {
    /// 奥行きの無い一枚。
    pub(super) const fn flat(size: Size<u32>) -> Cells {
        Cells { size, depth: 1 }
    }
}

/// 奥行きのある読み込む元の画素の並び。
#[derive(Clone, Copy, Debug)]
pub struct Solid<'a> {
    /// 先頭の面 (`bytes` は全部の面)。
    pub slice: Image<'a>,
    /// 奥行き。
    pub depth: u32,
    /// 面の始まりの間のバイト数。
    pub slice_pitch: u32,
}

impl Texels for Image<'_> {
    fn cells(&self) -> Cells {
        Cells::flat(Size { width: self.width, height: self.height })
    }

    fn texel(&self, At { x, y, z }: At, key: u32) -> Option<[f32; 4]> {
        let color = self.format.decode(self.pixel(x, y).filter(|_| z == 0)?);
        Some(keyed(self.format, color, key))
    }
}

impl Texels for Solid<'_> {
    fn cells(&self) -> Cells {
        Cells { size: Size { width: self.slice.width, height: self.slice.height }, depth: self.depth }
    }

    fn texel(&self, At { x, y, z }: At, key: u32) -> Option<[f32; 4]> {
        self.face(z)?.texel(At { x, y, z: 0 }, key)
    }
}

impl<'a> Solid<'a> {
    /// `z` 番目の面。奥行きの外か並びに無ければ `None`。
    pub(super) fn face(&self, z: u32) -> Option<Image<'a>> {
        let from = u64::from(z).checked_mul(u64::from(self.slice_pitch))?;
        let bytes = self.slice.bytes.get(usize::try_from(from).ok()?..)?;
        (z < self.depth).then_some(Image { bytes, ..self.slice })
    }
}

/// 塊から展開した色の並び (行の順の A・R・G・B)。
#[derive(Clone, Copy, Debug)]
pub struct Colors<'a> {
    /// 大きさ。
    pub size: Size<u32>,
    /// 画素。
    pub colors: &'a [[f32; 4]],
}

impl Texels for Colors<'_> {
    fn cells(&self) -> Cells {
        Cells::flat(self.size)
    }

    fn texel(&self, At { x, y, z }: At, key: u32) -> Option<[f32; 4]> {
        let at = u64::from(y).checked_mul(u64::from(self.size.width))?.checked_add(u64::from(x))?;
        let color = *self.colors.get(usize::try_from(at).ok().filter(|_| z == 0)?)?;
        Some(keyed(Format::A8R8G8B8, color, key))
    }
}

/// 色抜きの色 `key` と同じ色は透明な黒。
pub(super) fn keyed(format: Format, color: [f32; 4], key: u32) -> [f32; 4] {
    if key != 0 && format.matches_key(color, key) { [0.0; 4] } else { color }
}

impl Image<'_> {
    /// `(x, y)` の画素のバイト。並びの外なら `None`。
    pub(super) fn pixel(&self, x: u32, y: u32) -> Option<&[u8]> {
        let size = self.format.bytes();
        let start = u64::from(y).checked_mul(u64::from(self.pitch))?.checked_add(u64::from(x).checked_mul(u64::from(size))?)?;
        let start = usize::try_from(start).ok()?;
        self.bytes.get(start..start.checked_add(usize::try_from(size).ok()?)?)
    }
}

/// 同じ形式のままちょうど半分に縮める BOX。成分ごとの整数の平均で、半分は切り上げる。X8R8G8B8 の使わないバイトも平均する
/// (guest/d3dxtexdds.golden の 1555 と X8R8G8B8 の段)。
pub(super) fn averaged(source: Image<'_>, Size { width, height }: Size<u32>) -> Option<Vec<u8>> {
    let format = source.format;
    let fields = if format == Format::X8R8G8B8 { Format::A8R8G8B8.fields() } else { format.fields() };
    let near = |at: u32, from: u32, to: u32| {
        let first = if from == to { at } else { at.saturating_mul(2) };
        first..if from == to { at.saturating_add(1) } else { first.saturating_add(2) }
    };
    let stride = usize::try_from(format.bytes()).ok()?;
    let mut made = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let mut sums = [0u64; 4];
            let mut count = 0u64;
            for row in near(y, source.height, height) {
                for column in near(x, source.width, width) {
                    let word = word_of(source.pixel(column, row)?);
                    for (sum, at) in sums.iter_mut().zip(fields) {
                        *sum = sum.saturating_add(word >> at.shift & (1u64 << at.width.min(8)).saturating_sub(1));
                    }
                    count = count.saturating_add(1);
                }
            }
            let mut word = 0u64;
            for (sum, at) in sums.into_iter().zip(fields) {
                word |= sum.saturating_add(count / 2).checked_div(count)? << at.shift;
            }
            made.extend_from_slice(word.to_le_bytes().get(..stride)?);
        }
    }
    Some(made)
}

/// 画素のバイトを下の桁から並べた語。
pub(super) fn word_of(pixel: &[u8]) -> u64 {
    pixel.iter().take(8).rev().fold(0u64, |word, byte| (word << 8) | u64::from(*byte))
}

/// `source` を `to` の形式の `width`×`height` 画素にする。色抜きの色 `key` (A8R8G8B8、0 は無し) の元の画素は透明な黒にする。
///
/// 返すのは行の間に詰め物の無いバイト。形式も大きさも同じで色抜きが無ければ、バイトをそのまま写す。
///
/// # 契約
/// - 拒む: `source` の画素が並びに足りなければ `None`
/// - 後: `width * height` 画素のバイト @test(loads_have_the_targets_size) 同じ形式と大きさは写し @test(the_same_shape_is_copied)
#[must_use]
pub fn load(source: Image<'_>, to: Format, size: Size<u32>, filter: Filter, key: u32) -> Option<Vec<u8>> {
    let Size { width, height } = size;
    let empty = source.width == 0 || source.height == 0;
    if !empty && key == 0 && to == source.format && size == (Size { width: source.width, height: source.height }) {
        let mut made = Vec::new();
        for y in 0..height {
            for x in 0..width {
                made.extend_from_slice(source.pixel(x, y)?);
            }
        }
        return Some(made);
    }
    // 大きさが同じなら、どのフィルタでも画素を一つずつ直す (ディザは残る)。
    let same = size == (Size { width: source.width, height: source.height });
    let filter = if same { Filter { kind: Kind::None, ..filter } } else { filter };
    let halved = halved(Size { width: source.width, height: source.height }, size);
    if halved && filter.kind == Kind::Box && !filter.dither && key == 0 && to == source.format && to.narrow() {
        return averaged(source, size);
    }
    packed(&source, to, Cells::flat(size), filter, key)
}

/// `source` を [`load`] と同じ規則で `to` の形式の `cells` の画素にする。奥行きの軸は面の軸と同じに扱い、返すのは面も行も詰めたバイト。
///
/// # 契約
/// - 拒む: `source` の画素が並びに足りなければ `None`
/// - 後: `width * height * depth` 画素のバイト @test(solids_have_the_targets_size) 同じ形式と大きさは写し @test(the_same_solid_is_copied)
#[must_use]
pub fn load_solid(source: Solid<'_>, to: Format, cells: Cells, filter: Filter, key: u32) -> Option<Vec<u8>> {
    let same = cells == source.cells();
    if same && key == 0 && to == source.slice.format && source.depth != 0 && source.slice.width != 0 && source.slice.height != 0 {
        let mut made = Vec::new();
        for z in 0..cells.depth {
            made.extend_from_slice(&load(source.face(z)?, to, cells.size, filter, key)?);
        }
        return Some(made);
    }
    let filter = if same { Filter { kind: Kind::None, ..filter } } else { filter };
    packed(&source, to, cells, filter, key)
}

/// `source` を [`load`] と同じ規則で `to` の形式の `size` の画素にする。
///
/// # 契約
/// - 拒む: `source` の画素が並びに足りなければ `None`
/// - 後: `width * height` 画素のバイト @test(colors_load_like_packed_pixels)
#[must_use]
pub fn load_colors(source: Colors<'_>, to: Format, size: Size<u32>, filter: Filter, key: u32) -> Option<Vec<u8>> {
    let filter = if size == source.size { Filter { kind: Kind::None, ..filter } } else { filter };
    packed(&source, to, Cells::flat(size), filter, key)
}

/// 立体のどの軸もちょうど半分 (か 1 から 1) か。
pub(super) fn halved_solid(from: Cells, to: Cells) -> bool {
    halved(from.size, to.size) && ((from.depth == 1 && to.depth == 1) || to.depth.checked_mul(2) == Some(from.depth))
}

pub(super) fn packed(source: &impl Texels, to: Format, cells: Cells, filter: Filter, key: u32) -> Option<Vec<u8>> {
    let Cells { size: Size { width, height }, depth } = cells;
    let stride = usize::try_from(to.bytes()).ok()?;
    let pixels = u64::from(width).checked_mul(u64::from(height))?.checked_mul(u64::from(depth))?;
    let count = usize::try_from(pixels.checked_mul(u64::from(to.bytes()))?).ok()?;
    let mut made = Vec::with_capacity(count);
    let from = source.cells();
    let halved = halved_solid(from, cells);
    let precision = if filter.kind == Kind::Box && halved && from.depth == 1 { Precision::Single } else { Precision::Double };
    let across = kernel(filter.kind, Axis { from: from.size.width, to: width, mirror: filter.mirror_u, halved });
    let down = kernel(filter.kind, Axis { from: from.size.height, to: height, mirror: filter.mirror_v, halved });
    let deep = kernel(filter.kind, Axis { from: from.depth, to: depth, mirror: filter.mirror_w, halved });
    // ちょうど半分の BOX は画素を順に足し、他は軸ごとの和を先に取る (どちらも実機の丸めと同じ順)。
    let sequential = filter.kind == Kind::Box && halved;
    for (slice, planes) in (0..depth).zip(&deep) {
        for (y, rows) in (0..height).zip(&down) {
            for (x, columns) in (0..width).zip(&across) {
                // 和は内側から横、奥行き、縦の順に取る (guest/d3dxtexcube.golden の丸め)。
                let mut color = [0.0f32; 4];
                for &(row, row_weight) in rows {
                    let mut slab = if sequential { color } else { [0.0f32; 4] };
                    let scale = if sequential { row_weight } else { 1.0 };
                    for &(z, plane_weight) in planes {
                        let mut line = if sequential { slab } else { [0.0f32; 4] };
                        let scale = if sequential { plane_weight * scale } else { 1.0 };
                        for &(column, column_weight) in columns {
                            let texel = source.texel(At { x: column, y: row, z }, key)?;
                            for (sum, value) in line.iter_mut().zip(texel) {
                                *sum += value * (column_weight * scale);
                            }
                        }
                        if sequential {
                            slab = line;
                        } else {
                            for (sum, value) in slab.iter_mut().zip(line) {
                                *sum += value * plane_weight;
                            }
                        }
                    }
                    if sequential {
                        color = slab;
                    } else {
                        for (sum, value) in color.iter_mut().zip(slab) {
                            *sum += value * row_weight;
                        }
                    }
                }
                made.extend_from_slice(to.encode(color, bias(filter.dither, At { x, y, z: slice }, width), precision).get(..stride)?);
            }
        }
    }
    Some(made)
}
