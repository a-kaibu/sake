//! 大きさを変えながら持つ画像。

use super::*;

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
    pub(super) const fn row(&self) -> usize {
        index(self.size.width).saturating_mul(self.parts)
    }

    /// 列 `column`・行 `line` の画素の成分 `part`。端の外は反対の端に回り込む。
    ///
    /// # 契約
    /// - 後: 回り込んだ画素の成分。画素の無い画像は 0 @test(enlarging_wraps_around_the_edges)
    pub(super) fn at(&self, [column, line]: [i64; 2], part: usize) -> u16 {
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
    pub(super) fn average(&self, [columns, rows]: [Span; 2], part: usize) -> u16 {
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
    pub(super) fn halved(&self, size: Extent) -> Sheet {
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
pub(super) fn ratio(from: u32, to: u32) -> f32 {
    narrow(f64::from(from) / f64::from(to))
}

/// 出力の画素が覆う入力の区間。
#[derive(Clone, Copy)]
pub(super) struct Span {
    /// 下の端。
    pub(super) low: f32,
    /// 上の端。
    pub(super) high: f32,
}

impl Span {
    /// 区間にかかる画素と、かかる長さ。
    ///
    /// # 契約
    /// - 後: 下から順 @test(enlarging_wraps_around_the_edges)
    pub(super) fn pixels(self) -> impl Iterator<Item = (i64, f32)> {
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
pub(super) fn covered(step: f32, at: u32) -> Span {
    let middle = step * narrow(f64::from(at) + 0.5);
    let half = step.max(1.0) / 2.0;
    Span { low: middle - half, high: middle + half }
}
