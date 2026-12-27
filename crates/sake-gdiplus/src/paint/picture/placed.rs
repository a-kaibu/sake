//! 置く絵の一行ぶんの色。

use std::ops::Range;

use sake::win::env::abi::Batch;
use sake_cpu::exec::MemFault;
use sake_gdiplus_rules::paint::mix::{low_word, recast};
use sake_gdiplus_rules::paint::sample::{Blend, Pair, Span};
use sake_gdiplus_rules::pixel::format::PixelFormat;
use sake_gdiplus_rules::pixel::spot::pixel;

use crate::attributes::Adjust;
use crate::image::sheet::{Placed as _, Plane};

/// 元の画素の拾い方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::paint) enum Sampling {
    /// 一番近い画素を写す。
    Nearest,
    /// 囲む四つの画素を混ぜる。
    Bilinear,
}

/// 装置の画素の上に、伸び縮みさせて置く絵。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::paint) struct Placed {
    /// 元の画素。
    pub(super) plane: Plane,
    /// 横の対応。
    pub(super) across: Span,
    /// 縦の対応。
    pub(super) down: Span,
    /// 画素の拾い方。
    pub(super) sampling: Sampling,
    /// 元の画素の色の変え方。
    pub(super) adjust: Option<Box<Adjust>>,
}

impl Placed {
    /// 元の行 `index` のバイト。絵の外の行は空。
    ///
    /// # 契約
    /// - 拒む: 元の画素に触れられなければ `MemFault`
    /// - 失敗: 変えうる memory — 読むために借りる。ゲストの状態は変えない
    #[flux_rs::spec(fn(&Self, &mut Batch, Option<i64>) -> Result<Vec<u8>, MemFault>)]
    fn row(&self, memory: &mut Batch<'_, '_>, index: Option<i64>) -> Result<Vec<u8>, MemFault> {
        let Some(index) = index.and_then(|index| u32::try_from(index).ok()).filter(|index| *index < self.plane.height) else { return Ok(Vec::new()) };
        let mut bytes = vec![0; self.plane.span(self.plane.width)];
        let (at, _) = self.plane.place(0, index);
        memory.read(at, &mut bytes)?;
        Ok(bytes)
    }

    /// 行のバイト `row` の画素 `column` の、不透明度を掛けた色。色の行列があれば、掛けていない色を変えてから掛ける。絵の外は 0。
    fn color(&self, row: &[u8], column: Option<i64>) -> u32 {
        let value = column.and_then(|column| u32::try_from(column).ok()).filter(|column| *column < self.plane.width).and_then(|column| pixel(self.plane.format, row, column));
        let Some(value) = value else { return 0 };
        match &self.adjust {
            None => low_word(recast(self.plane.format, PixelFormat::Pargb32, value)),
            Some(adjust) => {
                let straight = adjust.apply(low_word(recast(self.plane.format, PixelFormat::Argb32, value)));
                low_word(recast(PixelFormat::Argb32, PixelFormat::Pargb32, u64::from(straight)))
            }
        }
    }

    /// 行 `y` の画素 `columns` の、不透明度を掛けた色。絵の外は 0。
    ///
    /// # 契約
    /// - 拒む: 元の画素に触れられなければ `MemFault`
    /// - 後: 画素ごとの、拾い方どおりの色 @test(sake::guests gdipdk::the_default_host_matches_windows)
    /// - 失敗: 変えうる memory — 読むために借りる。ゲストの状態は変えない
    #[flux_rs::spec(fn(&Self, &mut Batch, u32, Range<u32>) -> Result<Vec<u32>, MemFault>)]
    pub(in crate::paint) fn line(&self, memory: &mut Batch<'_, '_>, y: u32, columns: Range<u32>) -> Result<Vec<u32>, MemFault> {
        match self.sampling {
            Sampling::Nearest => {
                // 縦だけは、元の範囲の外の行を読まない。横は範囲の外の列も読む。
                let row = self.row(memory, self.down.nearest_row(y).filter(|row| self.down.covers(*row)))?;
                Ok(columns.map(|x| self.color(&row, self.across.nearest(x))).collect())
            }
            Sampling::Bilinear => {
                let Some(down) = self.down.blend(y) else { return Ok(columns.map(|_| 0).collect()) };
                let [above, below] = neighbors(down);
                let rows = [self.row(memory, above)?, self.row(memory, below)?];
                let mixed = |across: Blend| {
                    let [first, next] = rows.each_ref().map(|row| {
                        let [first, next] = neighbors(across).map(|column| self.color(row, column));
                        across.mix(Pair { first, next })
                    });
                    down.mix(Pair { first, next })
                };
                Ok(columns
                    .map(|x| match self.across.blend(x) {
                        Some(across) => mixed(across),
                        None => 0,
                    })
                    .collect())
            }
        }
    }
}

/// 混ぜる二つの画素の番号。
const fn neighbors(blend: Blend) -> [Option<i64>; 2] {
    [Some(blend.first), blend.first.checked_add(1)]
}
