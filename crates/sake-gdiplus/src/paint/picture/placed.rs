//! 置く絵の一行ぶんの色。

use std::ops::Range;

use sake_geom::Point;
use sake_gdiplus_rules::paint::cover::Line;
use sake_gdiplus_rules::paint::cubic::Cubic;
use sake_gdiplus_rules::paint::part::Part;
use sake_gdiplus_rules::paint::stretch::{Kernel, Stretch, upright};
use sake_gdiplus_rules::paint::turned::{Filter, Source, Tap, Tilted};
use sake_ordered::BTreeMap;

use sake::win::env::abi::Batch;
use sake_cpu::exec::MemFault;
use sake_gdiplus_rules::paint::mix::recast;
use sake_num::low_word;
use sake_gdiplus_rules::paint::wrap::Wrap;
use sake_num::{Absent, OrAbsent as _};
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
    /// 周りの 16 画素を混ぜる。
    Cubic,
    /// 核を積分した重みで混ぜる。
    Stretched(Kernel),
}

/// 絵の置き方。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::paint) enum Laying {
    /// 軸に沿って伸び縮みさせて置く。
    Straight {
        /// 横の対応。
        across: Span,
        /// 縦の対応。
        down: Span,
    },
    /// 軸に沿って整数の位置に置き、双三次で伸び縮みさせる。
    Cubic {
        /// 伸び縮み。
        cubic: Cubic,
        /// 元の範囲が絵の一部なら、その範囲。
        part: Option<Part>,
    },
    /// 高品質の補間で伸び縮みさせて置く。
    Stretched {
        /// 伸び縮み。
        stretch: Stretch,
        /// 元の範囲が絵の一部なら、その範囲。
        part: Option<Part>,
    },
    /// 回したり傾けたり裏返したりして置く。`width` は描く先の絵の幅。
    Tilted {
        /// 置き方。
        tilted: Box<Tilted>,
        /// 描く先の絵の幅。
        width: u32,
    },
}

/// 装置の画素の上に置く絵。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::paint) struct Placed {
    /// 元の画素。
    pub(super) plane: Plane,
    /// 番号の色の絵のパレット。他の並びでは空。
    pub(super) colors: Vec<u32>,
    /// 置き方。
    pub(super) laying: Laying,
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
        let wrap = self.adjust.as_ref().and_then(|adjust| adjust.wrap());
        let found = index.and_then(|index| match wrap {
            Some(wrap) => wrap.row(index, self.plane.height),
            None => u32::try_from(index).ok().filter(|index| *index < self.plane.height),
        });
        let Some(index) = found else { return Ok(Vec::new()) };
        let mut bytes = vec![0; self.plane.span(self.plane.width)];
        let (at, _) = self.plane.place(0, index);
        memory.read(at, &mut bytes)?;
        Ok(bytes)
    }

    /// 行のバイト `row` の画素 `column` の、不透明度を掛けた色。色の行列があれば、掛けていない色を変えてから掛ける。
    /// 絵の外は、折り返しの指定が無ければ 0、一色にする指定ならその色 (不透明度を掛けた値とみなし、色のキーと行列は掛けない)。
    fn color(&self, row: &[u8], column: Option<i64>) -> u32 {
        let wrap = self.adjust.as_ref().and_then(|adjust| adjust.wrap());
        let found = column.and_then(|column| match wrap {
            Some(wrap) => wrap.column(column, self.plane.width),
            None => u32::try_from(column).ok().filter(|column| *column < self.plane.width),
        });
        let Some(value) = found.and_then(|column| pixel(self.plane.format, row, column)) else {
            // 外の色は、不透明度を掛けた色としてそのまま混ぜる。
            return wrap.and_then(Wrap::outside).absent(Absent::Omitted, 0);
        };
        // 番号の色の絵はパレットの色にする。パレットに無い番号は不透明な黒 (guest/gdipix.golden)。
        let (format, value) = if self.plane.format.indexed() {
            let found = usize::try_from(value).ok().and_then(|index| self.colors.get(index));
            (PixelFormat::Argb32, u64::from(found.copied().absent(Absent::PastEnd, 0xff00_0000)))
        } else {
            (self.plane.format, value)
        };
        match &self.adjust {
            None => low_word(recast(format, PixelFormat::Pargb32, value)),
            Some(adjust) => {
                let straight = adjust.apply(low_word(recast(format, PixelFormat::Argb32, value)));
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
        match &self.laying {
            Laying::Straight { across, down } => self.straight(memory, (*across, *down), (y, columns)),
            Laying::Cubic { cubic, part } => self.cubic(memory, (*cubic, *part), (y, columns)),
            Laying::Stretched { stretch, part } => self.stretched(memory, (stretch, *part), (y, columns)),
            Laying::Tilted { tilted, width } => self.tilted(memory, tilted, (Line { y, width: *width }, columns)),
        }
    }

    /// 軸に沿って置く絵の行の色。
    ///
    /// # 契約
    /// - 拒む: 元の画素に触れられなければ `MemFault`
    /// - 失敗: 変えうる memory — 読むために借りる。ゲストの状態は変えない
    #[flux_rs::spec(fn(&Self, &mut Batch, (Span, Span), (u32, Range<u32>)) -> Result<Vec<u32>, MemFault>)]
    fn straight(&self, memory: &mut Batch<'_, '_>, (across, down): (Span, Span), (y, columns): (u32, Range<u32>)) -> Result<Vec<u32>, MemFault> {
        match self.sampling {
            Sampling::Nearest => {
                // 折り返しの指定が無ければ、縦だけは元の範囲の外の行を読まない。横はいつも範囲の外の列も読む。
                let folds = self.adjust.as_ref().is_some_and(|adjust| adjust.wrap().is_some());
                let row = self.row(memory, down.nearest_row(y).filter(|row| folds || down.covers(*row)))?;
                Ok(columns.map(|x| self.color(&row, across.nearest(x))).collect())
            }
            // 双三次は Laying::Cubic、高品質は Laying::Stretched だけが使う。
            Sampling::Bilinear | Sampling::Cubic | Sampling::Stretched(_) => {
                let Some(down) = down.blend(y) else { return Ok(columns.map(|_| 0).collect()) };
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
                    .map(|x| match across.blend(x) {
                        Some(across) => mixed(across),
                        None => 0,
                    })
                    .collect())
            }
        }
    }

    /// 元の画素 `at` の色。読んだ行は `lines` に覚えておく。
    ///
    /// # 契約
    /// - 拒む: 元の画素に触れられなければ `MemFault`
    /// - 失敗: 変えうる memory — 読むために借りる。ゲストの状態は変えない
    #[flux_rs::spec(fn(&Self, &mut Batch, &mut BTreeMap<i64, Vec<u8>>, Source) -> Result<u32, MemFault>)]
    fn kept(&self, memory: &mut Batch<'_, '_>, lines: &mut BTreeMap<i64, Vec<u8>>, at: Source) -> Result<u32, MemFault> {
        let row = lines.entry(at.row).or_try_insert_with(|| self.row(memory, Some(at.row)))?;
        Ok(self.color(row, Some(at.column)))
    }

    /// 双三次で伸び縮みさせる絵の行の色。
    ///
    /// # 契約
    /// - 拒む: 元の画素に触れられなければ `MemFault`
    /// - 後: 画素ごとの、周りの 16 画素を混ぜた色 @test(sake::guests gdipbc::the_default_host_matches_windows)
    /// - 失敗: 変えうる memory — 読むために借りる。ゲストの状態は変えない
    #[flux_rs::spec(fn(&Self, &mut Batch, (Cubic, Option<Part>), (u32, Range<u32>)) -> Result<Vec<u32>, MemFault>)]
    fn cubic(&self, memory: &mut Batch<'_, '_>, (cubic, part): (Cubic, Option<Part>), (y, columns): (u32, Range<u32>)) -> Result<Vec<u32>, MemFault> {
        let Some(line) = cubic.row(Point { x: columns.start, y }) else { return Ok(columns.map(|_| 0).collect()) };
        let mut lines: BTreeMap<i64, Vec<u8>> = BTreeMap::new();
        // 一部を元の範囲にした双三次は、行だけを範囲の周りの帯から拾う。
        let mut color = |at: Source| {
            let at = match part {
                Some(part) => {
                    let wrap = self.adjust.as_ref().and_then(|adjust| adjust.wrap());
                    let Some(row) = part.row(at.row, wrap) else { return Ok(wrap.and_then(Wrap::outside).absent(Absent::Omitted, 0)) };
                    Source { column: part.column(at.column), row }
                }
                None => at,
            };
            self.kept(memory, &mut lines, at)
        };
        columns.map(|x| line.color(x, &mut color)).collect()
    }

    /// 高品質の補間で伸び縮みさせる絵の行の色。元の行を横に混ぜてから、縦に混ぜる。
    ///
    /// # 契約
    /// - 拒む: 元の画素に触れられなければ `MemFault`
    /// - 後: 画素ごとの、重みを掛けた画素の色 @test(sake::guests gdiphq::the_default_host_matches_windows)
    /// - 失敗: 変えうる memory — 読むために借りる。ゲストの状態は変えない
    #[flux_rs::spec(fn(&Self, &mut Batch, (&Stretch, Option<Part>), (u32, Range<u32>)) -> Result<Vec<u32>, MemFault>)]
    fn stretched(&self, memory: &mut Batch<'_, '_>, (stretch, part): (&Stretch, Option<Part>), (y, columns): (u32, Range<u32>)) -> Result<Vec<u32>, MemFault> {
        let wrap = self.adjust.as_ref().and_then(|adjust| adjust.wrap());
        let mut rows = Vec::new();
        for tap in stretch.rows(y) {
            let row = match part {
                Some(part) => part.row(tap.at, wrap),
                None => Some(tap.at),
            };
            if let Some(at) = row {
                rows.push(sake_gdiplus_rules::paint::stretch::Tap { at, ..tap });
            }
        }
        let mut lines: BTreeMap<i64, Vec<u8>> = BTreeMap::new();
        let mut colors = Vec::new();
        for x in columns {
            let mut mixed = Vec::new();
            if let Some(column) = stretch.column(x) {
                for tap in &rows {
                    mixed.push((*tap, column.mix(|at| self.kept(memory, &mut lines, Source { column: part.map(|part| part.column(at)).absent(Absent::Omitted, at), row: tap.at }))?));
                }
            }
            colors.push(upright(&mixed));
        }
        Ok(colors)
    }

    /// 回して置く絵の行の色。一本の走査線は元の絵の複数の行を拾うので、読んだ行を覚えておく。
    ///
    /// # 契約
    /// - 拒む: 元の画素に触れられなければ `MemFault`
    /// - 後: 画素ごとの、拾う元の画素の色 @test(sake::guests gdiprt::the_default_host_matches_windows)
    /// - 失敗: 変えうる memory — 読むために借りる。ゲストの状態は変えない
    #[flux_rs::spec(fn(&Self, &mut Batch, &Tilted, (Line, Range<u32>)) -> Result<Vec<u32>, MemFault>)]
    fn tilted(&self, memory: &mut Batch<'_, '_>, tilted: &Tilted, (line, columns): (Line, Range<u32>)) -> Result<Vec<u32>, MemFault> {
        let filter = match self.sampling {
            Sampling::Nearest => Filter::Nearest,
            Sampling::Bilinear | Sampling::Cubic | Sampling::Stretched(_) => Filter::Bilinear,
        };
        let mut lines: BTreeMap<i64, Vec<u8>> = BTreeMap::new();
        let mut color = |at: Source| self.kept(memory, &mut lines, at);
        let mut colors = Vec::new();
        for tap in tilted.taps(line, columns, filter) {
            colors.push(match tap {
                Some(Tap::Copy(at)) => color(at)?,
                Some(Tap::Mix(cross)) => cross.mix(&mut color)?,
                None => 0,
            });
        }
        Ok(colors)
    }
}

/// 混ぜる二つの画素の番号。
const fn neighbors(blend: Blend) -> [Option<i64>; 2] {
    [Some(blend.first), blend.first.checked_add(1)]
}
