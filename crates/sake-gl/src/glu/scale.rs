//! glu32 の画像の拡大縮小 (gluScaleImage と gluBuild*Mipmaps)。成分は 16 ビットにして持つ (Windows 実機、
//! docs/measured/opengl32.md)。

use sake_num::{Absent, OrAbsent};

use crate::image::{Element, Image, Packing, Piece, PixelFormat, TypeName, words};
use crate::number::{index, narrow, whole, word};
use crate::pixel::{Alignment, Store};

/// gluBuild*Mipmaps が段を glTexImage に渡すときの型の語 (GL_UNSIGNED_SHORT)。成分を 16 ビットのまま渡す。
pub const LEVEL_TYPE: u32 = 0x1403;

/// 画像 `image` の、並び `store` の中の行 `line`。glu は、一画素が一ビットの画像でも、成分の数だけのビットを並べる。
///
/// # 契約
/// - 後: 要素の画像は [`Image::piece`]。一ビットの画像は、幅・行の長さ・飛ばす画素を成分の数の倍にした [`Image::piece`] @test(bitmaps_hold_a_bit_for_each_part)
#[must_use]
pub fn row_piece(image: &Image, store: &Store, line: u32) -> Piece {
    let parts = match image.packing {
        // 成分は多くて 4 つ。
        Packing::Bits => image.format.parts().iter().fold(0, |sum: u32, _| sum.saturating_add(1)),
        Packing::Elements(_) => 1,
    };
    let stretched = Image { width: image.width.saturating_mul(parts), ..*image };
    let store = Store { row_length: store.row_length.saturating_mul(parts), skip_pixels: store.skip_pixels.saturating_mul(parts), ..*store };
    stretched.piece(&store, line, sake_geom::Span { start: 0, len: stretched.width })
}

/// 画像の大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Extent {
    /// 幅。
    pub width: u32,
    /// 高さ。
    pub height: u32,
}

/// gluScaleImage と gluBuild*Mipmaps が返す誤り (GLU_INVALID_ENUM など)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// 知らない形式か型。
    Enum,
    /// 使えない大きさ。
    Value,
    /// 持てない大きさの画像。
    Memory,
    /// glBegin と glEnd の間か、今の文脈が無い。
    Unready,
}

impl Refusal {
    /// 関数の返す値。
    ///
    /// # 契約
    /// - 後: Windows の返す値 @test(refusals_have_the_measured_values)
    #[must_use]
    pub const fn code(self) -> u32 {
        match self {
            Refusal::Enum => 100_900,
            Refusal::Value => 100_901,
            Refusal::Memory => 100_902,
            Refusal::Unready => 0x505,
        }
    }
}

/// 画像の形式と型の語。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Words {
    /// 形式 (GL_RGB など)。
    pub format: u32,
    /// 型 (GL_FLOAT など)。
    pub kind: u32,
}

/// 形式と型の語 `words` の、大きさ `size` の画像。
///
/// # 契約
/// - 拒む: 知らない形式か型は [`Refusal::Enum`] @test(refusals_have_the_measured_values)
/// - 後: 大きさ `size` の画像
pub fn image_of(Words { format, kind }: Words, size: Extent) -> Result<Image, Refusal> {
    let (Some(format), Some(name)) = (PixelFormat::new(format), TypeName::new(kind)) else { return Err(Refusal::Enum) };
    Ok(Image { width: size.width, height: size.height, format, packing: Packing::from(name) })
}

/// 持てる成分の数の上限。超える大きさは、32 ビットのプロセスで領域を確保できない。
const LIMIT: u64 = 1 << 28;

impl Extent {
    /// 成分が `parts` 個の画像の、成分の数。
    ///
    /// # 契約
    /// - 後: 三つの数の積。2^28 を超えれば `None` @test(huge_images_are_refused)
    ///
    /// 篩型で絞らない: どの大きさでも
    #[must_use]
    pub fn values(self, parts: usize) -> Option<usize> {
        let Ok(parts) = u64::try_from(parts) else { return None };
        let count = u64::from(self.width).saturating_mul(u64::from(self.height)).saturating_mul(parts);
        (count <= LIMIT).then(|| index(word(count)))
    }

    /// gluBuild*Mipmaps の初めの段の大きさ: 一番近い 2 のべき乗 (間は上) で、`largest` まで。
    ///
    /// # 契約
    /// - 後: 幅と高さは `largest` 以下の 2 のべき乗 @test(sizes_round_to_the_nearest_power)
    ///
    /// 篩型で絞らない: どの大きさでも
    #[must_use]
    pub fn rounded(self, largest: u32) -> Extent {
        let nearest = |side: u32| {
            let low = 1_u32.checked_shl(side.max(1).ilog2()).absent(Absent::PastEnd, 1);
            let high = low.saturating_mul(2);
            if side.saturating_mul(2) >= low.saturating_mul(3) { high.min(largest) } else { low.min(largest) }
        };
        Extent { width: nearest(self.width), height: nearest(self.height) }
    }

    /// 次の段の大きさ。
    ///
    /// # 契約
    /// - 後: 幅と高さは半分 (1 より小さくしない)。どちらも 1 なら `None` @test(levels_halve_down_to_one)
    ///
    /// 篩型で絞らない: どの大きさでも
    #[must_use]
    pub(crate) fn smaller(self) -> Option<Extent> {
        (self.width > 1 || self.height > 1).then(|| Extent { width: (self.width / 2).max(1), height: (self.height / 2).max(1) })
    }
}

/// 色の番号とステンシルの値は、倍率を掛けないでそのまま持つ。
///
/// # 契約
/// - 後: 色の番号かステンシルの値なら真 @test(elements_become_sixteen_bits)
#[must_use]
pub const fn indexed(format: PixelFormat) -> bool {
    matches!(format, PixelFormat::ColorIndex | PixelFormat::StencilIndex)
}

/// 整数の下の 16 ビット。
///
/// # 契約
/// - 後: 0 の方へ切り捨てた整数の下の 16 ビット。NaN と 64 ビットを超える値は 0 @test(elements_become_sixteen_bits)
///
/// 篩型で絞らない: どの値でも
fn low(value: f64) -> u16 {
    // 範囲の外は、x87 の整数への変換の「不定」の値 (0x8000000000000000) の下の 16 ビット。
    if value.abs() >= 9_223_372_036_854_775_808.0 {
        return 0;
    }
    let [first, second, ..] = whole(value).to_le_bytes();
    u16::from_le_bytes([first, second])
}

/// 要素の数 `number` (型は `element`) の 16 ビットの成分。
///
/// # 契約
/// - 後: 色は型の最も大きい値がほぼ 65535 になる倍率 (符号の付いた型は負の数が回り込む)。`indexed` はそのまま @test(elements_become_sixteen_bits)
///
/// 篩型で絞らない: どの値でも
#[must_use]
pub fn widen(element: Element, number: f64, indexed: bool) -> u16 {
    if indexed {
        // 小数の番号は 32 ビットの整数への変換で、範囲の外は 0。
        let outside = element == Element::Float && number.abs() >= 2_147_483_648.0;
        return if outside { 0 } else { low(number) };
    }
    match element {
        Element::UnsignedByte => low(number * 257.0),
        Element::Byte => low(number * 516.0),
        Element::UnsignedShort => low(number),
        Element::Short => low(number * 2.0),
        Element::UnsignedInt => low((number / 65536.0).floor()),
        Element::Int => low((number / 32768.0).floor()),
        Element::Float => low(f64::from(narrow(number) * 65535.0)),
    }
}

/// 16 ビットの成分 `value` の要素。
///
/// # 契約
/// - 後: [`widen`] の逆向きの倍率 (切り捨て)。`indexed` は数をそのまま型にする @test(elements_become_sixteen_bits)
#[must_use]
pub fn narrowed(element: Element, value: u16, indexed: bool) -> [u8; 4] {
    if indexed {
        return match element {
            Element::Float => f32::from(value).to_le_bytes(),
            Element::Byte | Element::UnsignedByte | Element::Short | Element::UnsignedShort | Element::Int | Element::UnsignedInt => u32::from(value).to_le_bytes(),
        };
    }
    let wide = u32::from(value).wrapping_mul(65537);
    match element {
        Element::UnsignedByte => u32::from(value >> 8).to_le_bytes(),
        Element::Byte => u32::from(value >> 9).to_le_bytes(),
        Element::UnsignedShort => u32::from(value).to_le_bytes(),
        Element::Short => u32::from(value >> 1).to_le_bytes(),
        Element::UnsignedInt => wide.to_le_bytes(),
        Element::Int => (wide >> 1).to_le_bytes(),
        Element::Float => (f32::from(value) / 65535.0).to_le_bytes(),
    }
}

/// glu の中の画像。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sheet {
    /// 大きさ。
    pub size: Extent,
    /// 一画素の成分の数。
    pub parts: usize,
    /// 下の行からの成分。
    pub values: Vec<u16>,
}

impl Sheet {
    /// 一行の成分の数。
    ///
    /// # 契約
    /// - 後: 幅と成分の数の積 @test(levels_halve_down_to_one)
    ///
    /// 篩型で絞らない: どの大きさでも
    const fn row(&self) -> usize {
        index(self.size.width).saturating_mul(self.parts)
    }

    /// 列 `column`・行 `line` の画素の成分 `part`。端の外は反対の端に回り込む。
    ///
    /// # 契約
    /// - 後: 回り込んだ画素の成分。画素の無い画像は 0 @test(enlarging_wraps_around_the_edges)
    fn at(&self, [column, line]: [i64; 2], part: usize) -> u16 {
        let wrap = |at: i64, side: u32| index(word(at.checked_rem_euclid(i64::from(side)).absent(Absent::DividedByZero, 0).cast_unsigned()));
        let offset = wrap(line, self.size.height).saturating_mul(self.row()).saturating_add(wrap(column, self.size.width).saturating_mul(self.parts)).saturating_add(part);
        self.values.get(offset).copied().absent(Absent::PastEnd, 0)
    }

    /// 大きさ `size` にした画像。丁度半分なら四つの画素の平均 (四捨五入)、他は、出力の画素が覆う入力の面積で重みを付けた
    /// 平均 (切り捨て)。広げる軸は、覆う幅を入力の一画素にして、端を回り込む。
    ///
    /// # 契約
    /// - 後: 大きさ `size`、同じ成分の数。大きすぎるか、画素の無い入力なら `None` @test(halving_rounds_and_boxes_truncate) @test(enlarging_wraps_around_the_edges) @test(sake::guests gluimage::the_default_host_matches_windows)
    #[must_use]
    pub fn scaled(&self, size: Extent) -> Option<Sheet> {
        let total = size.values(self.parts)?;
        if self.size.width == 0 || self.size.height == 0 {
            return None;
        }
        if size.width.checked_mul(2) == Some(self.size.width) && size.height.checked_mul(2) == Some(self.size.height) {
            return Some(self.halved(size));
        }
        let steps = [ratio(self.size.width, size.width), ratio(self.size.height, size.height)];
        let [across, up] = steps;
        let mut values = Vec::with_capacity(total);
        for line in 0..size.height {
            let rows = covered(up, line);
            for column in 0..size.width {
                let columns = covered(across, column);
                for part in 0..self.parts {
                    values.push(self.average([columns, rows], part));
                }
            }
        }
        Some(Sheet { size, parts: self.parts, values })
    }

    /// 入力の区間 `columns`・`rows` を覆う画素の、成分 `part` の平均。和も商も単精度。
    ///
    /// # 契約
    /// - 後: 覆う面積で重みを付けた平均の切り捨て @test(halving_rounds_and_boxes_truncate)
    fn average(&self, [columns, rows]: [Span; 2], part: usize) -> u16 {
        let (mut total, mut area) = (0.0_f32, 0.0_f32);
        for (line, height) in rows.pixels() {
            for (column, width) in columns.pixels() {
                let weight = width * height;
                total += f32::from(self.at([column, line], part)) * weight;
                area += weight;
            }
        }
        low(f64::from(total / area))
    }

    /// 縦と横を半分にした画像 (大きさは `size`)。
    ///
    /// # 契約
    /// - 後: 縦横とも縮むなら四つの画素の平均 (四捨五入)、片方の軸が一画素なら二つの画素の平均 (切り捨て) @test(halving_rounds_and_boxes_truncate) @test(levels_halve_down_to_one)
    fn halved(&self, size: Extent) -> Sheet {
        let both = self.size.width > 1 && self.size.height > 1;
        let (right, above) = (i64::from(self.size.width > 1), i64::from(self.size.height > 1));
        let mut values = Vec::new();
        for line in 0..size.height {
            let line = i64::from(line).saturating_mul(2);
            for column in 0..size.width {
                let column = i64::from(column).saturating_mul(2);
                for part in 0..self.parts {
                    let at = |across: i64, up: i64| u32::from(self.at([column.saturating_add(across), line.saturating_add(up)], part));
                    let average = if both {
                        at(0, 0).saturating_add(at(right, 0)).saturating_add(at(0, above)).saturating_add(at(right, above)).saturating_add(2) / 4
                    } else {
                        u32::midpoint(at(0, 0), at(right, above))
                    };
                    values.push(low(f64::from(average)));
                }
            }
        }
        Sheet { size, parts: self.parts, values }
    }

    /// gluBuild*Mipmaps の次の段。
    ///
    /// # 契約
    /// - 後: [`Extent::smaller`] の大きさの半分の画像。一画素の画像なら `None` @test(levels_halve_down_to_one) @test(sake::guests gluimage::the_default_host_matches_windows)
    #[must_use]
    pub fn next(&self) -> Option<Sheet> {
        Some(self.halved(self.size.smaller()?))
    }

    /// 並び `store` で読んだ行 `rows` (下から) の画像。行は [`row_piece`] のバイト。
    ///
    /// # 契約
    /// - 後: 画像の型と並びで読んだ成分 @test(rows_come_back_through_the_store)
    #[must_use]
    pub fn read(image: &Image, store: &Store, rows: &[Vec<u8>]) -> Sheet {
        let parts = image.format.parts().len();
        let indexed = indexed(image.format);
        let count = index(image.width).saturating_mul(parts);
        let mut values = Vec::new();
        for (line, bytes) in (0_u32..).zip(rows) {
            match image.packing {
                Packing::Bits => {
                    let first = usize::from(row_piece(image, store, line).bit);
                    let one = if indexed { 1 } else { u16::MAX };
                    values.extend((0..count).map(|at| {
                        let at = first.saturating_add(at);
                        let set = bytes.get(at / 8).copied().absent(Absent::PastEnd, 0) & store.bit(at) != 0;
                        if set { one } else { 0 }
                    }));
                }
                Packing::Elements(element) => {
                    values.extend(words(bytes, element, store.swap).into_iter().take(count).map(|word| widen(element, element.number(word), indexed)));
                }
            }
        }
        Sheet { size: Extent { width: image.width, height: image.height }, parts, values }
    }

    /// 行 `line` を並び `store` で書く。`old` は書く所の今のバイト (一画素が一ビットの画像が、他のビットを残す)。
    ///
    /// # 契約
    /// - 後: [`row_piece`] の長さのバイト @test(rows_come_back_through_the_store)
    #[must_use]
    pub fn written(&self, image: &Image, store: &Store, line: u32, old: &[u8]) -> Vec<u8> {
        let row = self.row();
        let start = index(line).saturating_mul(row);
        let values = self.values.get(start..start.saturating_add(row)).absent(Absent::PastEnd, &[]);
        let indexed = indexed(image.format);
        match image.packing {
            Packing::Bits => {
                let first = usize::from(row_piece(image, store, line).bit);
                let mut bytes = old.to_vec();
                for (at, value) in (first..).zip(values) {
                    let set = if indexed { value & 1 != 0 } else { value >> 15 != 0 };
                    if let Some(byte) = bytes.get_mut(at / 8) {
                        *byte = if set { *byte | store.bit(at) } else { *byte & !store.bit(at) };
                    }
                }
                bytes
            }
            Packing::Elements(element) => {
                let size = element.bytes();
                let mut bytes = vec![0; values.len().saturating_mul(size)];
                for (to, value) in bytes.chunks_exact_mut(size).zip(values) {
                    crate::image::put_word(to, narrowed(element, *value, indexed), store.swap);
                }
                bytes
            }
        }
    }

    /// 詰め物の無い並び ([`Sheet::PACKED`]) の行の画像。
    ///
    /// # 契約
    /// - 後: 下の行からの、`image` の型の行 @test(rows_come_back_through_the_store)
    #[must_use]
    pub fn packed(&self, image: &Image) -> Vec<Vec<u8>> {
        (0..self.size.height).map(|line| {
            let len = index(word(row_piece(image, &Sheet::PACKED, line).len));
            self.written(image, &Sheet::PACKED, line, &vec![0; len])
        }).collect()
    }

    /// 詰め物の無い並び。
    pub const PACKED: Store = Store { alignment: Alignment::One, ..Store::START };
}

/// 軸の、出力の一画素が進む入力の画素の数。
///
/// # 契約
/// - 後: 入力の辺を出力の辺で割った単精度の値 @test(halving_rounds_and_boxes_truncate)
///
/// 篩型で絞らない: どの辺でも (出力の辺が 0 なら使わない)
fn ratio(from: u32, to: u32) -> f32 {
    narrow(f64::from(from) / f64::from(to))
}

/// 出力の画素が覆う入力の区間。
#[derive(Clone, Copy)]
struct Span {
    /// 下の端。
    low: f32,
    /// 上の端。
    high: f32,
}

impl Span {
    /// 区間にかかる画素と、かかる長さ。
    ///
    /// # 契約
    /// - 後: 下から順 @test(enlarging_wraps_around_the_edges)
    fn pixels(self) -> impl Iterator<Item = (i64, f32)> {
        let (first, last) = (whole(f64::from(self.low).floor()), whole(f64::from(self.high).ceil()));
        (first..last).map(move |pixel| {
            let start = narrow(crate::number::real(pixel));
            (pixel, self.high.min(start + 1.0) - self.low.max(start))
        })
    }
}

/// 比が `step` の軸の、出力の画素 `at` が覆う区間。
///
/// # 契約
/// - 後: 画素の中心を合わせた、幅が `step` の区間。広げる軸 (`step` が 1 未満) は幅 1 @test(enlarging_wraps_around_the_edges)
///
/// 篩型で絞らない: どの画素でも
fn covered(step: f32, at: u32) -> Span {
    let middle = step * narrow(f64::from(at) + 0.5);
    let half = step.max(1.0) / 2.0;
    Span { low: middle - half, high: middle + half }
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests;
