//! JPEG の読んだ係数を、画素の行にするまで。

use super::blocks::Quants;
use super::samples::{Extent, Plane};
use super::{Block, Colors, Fault, Frame, ORDER, Pass, Rows, Scan, UNIT, blocks, samples};

/// 部品ごとの係数。一行は、単位の端まで入れた区画の数を持つ。
pub(super) struct Grid {
    pub(super) stride: usize,
    pub(super) rows: Vec<Vec<Block>>,
}

impl Grid {
    /// `row` 行目までの、まだ無い行を 0 の区画で足す。
    ///
    /// # 契約
    /// - 後: 前に読んだ係数は残る @test(jpegs_match_the_reference)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 行はどの値でも
    #[flux_rs::spec(fn(&mut Self, usize))]
    pub(super) fn reach(&mut self, row: usize) {
        while self.rows.len() <= row {
            self.rows.push(vec![[0; 64]; self.stride]);
        }
    }

    /// `spot` (行と列) の区画を貸す。
    ///
    /// # 契約
    /// - 拒む: まだ無い行か、列が一行の外なら `None`
    /// - 後: 前に読んだ係数の区画 @test(jpegs_match_the_reference)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 列はどの値でも (拒む)
    #[flux_rs::spec(fn(&mut Self, (usize, usize)) -> Option<&mut Block>)]
    pub(super) fn block(&mut self, (row, column): (usize, usize)) -> Option<&mut Block> {
        self.rows.get_mut(row)?.get_mut(column)
    }

    /// `spot` (行と列) の直流。
    ///
    /// # 契約
    /// - 後: まだ無い区画は 0 @test(jpegs_match_the_reference)
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(&Self, (usize, usize)) -> i16)]
    fn level(&self, (row, column): (usize, usize)) -> i16 {
        self.rows.get(row).and_then(|row| row.get(column)).and_then(|block| block.first()).copied().unwrap_or(0)
    }
}

/// 走査の広さ。
pub(super) struct Units {
    pub(super) wide: usize,
    pub(super) high: usize,
    /// 絵の単位の一行に入る、走査の行の数。
    pub(super) lines: usize,
}

/// 読んでいる絵。
pub(super) struct State {
    pub(super) frame: Frame,
    pub(super) planes: Vec<Plane>,
    pub(super) grids: Vec<Grid>,
    /// データの足りた終わりの単位の行。
    pub(super) good: usize,
}

impl State {
    /// 部品ごとの係数の置き場所を作る。
    ///
    /// # 契約
    /// - 後: 一行は単位の端までの区画 @test(jpegs_match_the_reference)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 見出しはどの値でも
    #[flux_rs::spec(fn(&mut Self))]
    pub(super) fn lay(&mut self) {
        for (part, plane) in self.frame.parts.iter().zip(&mut self.planes) {
            plane.stride = part.wide.saturating_mul(part.side);
            self.grids.push(Grid { stride: part.wide.next_multiple_of(part.across.max(1)), rows: Vec::new() });
        }
    }

    /// 走査の単位の数。
    ///
    /// # 契約
    /// - 拒む: 一つの単位に [`UNIT`] 個を超える区画は `Pixels` @test(broken_jpegs_answer_as_windows)
    /// - 後: 部品が一つなら、その部品の区画の数 @test(jpegs_match_the_reference)
    ///
    /// 篩型で絞らない: 見出しはどの値でも (拒む)
    #[flux_rs::spec(fn(&Self, &Scan) -> Result<Units, Fault>)]
    pub(super) fn units(&self, scan: &Scan) -> Result<Units, Fault> {
        let parts = || scan.parts.iter().filter_map(|&at| self.frame.parts.get(at));
        if let (Some(part), [_]) = (parts().next(), scan.parts.as_slice()) {
            return Ok(Units { wide: part.wide, high: part.high, lines: part.down });
        }
        if parts().map(|part| part.across.wrapping_mul(part.down)).fold(0, usize::wrapping_add) > UNIT {
            return Err(Fault::Pixels);
        }
        let (across, down) = self.frame.finest();
        Ok(Units {
            wide: usize::from(self.frame.width).div_ceil(across.saturating_mul(8)),
            high: usize::from(self.frame.height).div_ceil(down.saturating_mul(8)),
            lines: 1,
        })
    }

    /// 段階のある走査の段。部品の、届いたビットの数も進める。
    ///
    /// # 契約
    /// - 拒む: 規格に無い範囲とビットは `Pixels` @test(broken_jpegs_answer_as_windows)
    /// - 後: 走査の前のビットの数は、二つ目の走査からは前の値、初めは 0 @test(jpegs_match_the_reference)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 見出しはどの値でも (拒む)
    #[flux_rs::spec(fn(&mut Self, &Scan, u32) -> Result<Pass, Fault>)]
    pub(super) fn staged(&mut self, scan: &Scan, scans: u32) -> Result<Pass, Fault> {
        let band = if scan.start == 0 { scan.end == 0 } else { scan.start <= scan.end && scan.end < 64 && scan.parts.len() == 1 };
        if !band || scan.low > 13 || (scan.high != 0 && scan.low != scan.high.wrapping_sub(1)) {
            return Err(Fault::Pixels);
        }
        let (start, end, low) = (usize::from(scan.start), usize::from(scan.end), u32::from(scan.low));
        for &at in &scan.parts {
            let Some(part) = self.frame.parts.get_mut(at) else { continue };
            for (before, known) in part.before.iter_mut().zip(&part.known).skip(start.min(1)) {
                *before = if scans > 1 { *known } else { Some(0) };
            }
            for known in part.known.iter_mut().take(end.saturating_add(1)).skip(start) {
                *known = Some(low);
            }
        }
        Ok(if scan.high == 0 { Pass::First { start, end, low } } else { Pass::More { start, end, low } })
    }

    /// 単位の `line` 行目までの区画を標本にして、係数を捨てる。
    ///
    /// # 契約
    /// - 後: 部品ごとの標本が、単位の行だけ増える @test(jpegs_match_the_reference)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 行はどの値でも
    #[flux_rs::spec(fn(&mut Self, usize))]
    pub(super) fn render(&mut self, line: usize) {
        for ((part, grid), plane) in self.frame.parts.iter().zip(&mut self.grids).zip(&mut self.planes) {
            let Some(quants) = &part.quants else { continue };
            let start = line.wrapping_mul(part.down);
            for row in grid.rows.iter_mut().skip(start) {
                strip(row, quants, (part.wide, part.side), plane);
                *row = Vec::new();
            }
        }
    }

    /// 読み終えた係数を標本にする。
    ///
    /// # 契約
    /// - 後: 量子化の表の無い部品は 128 のまま。段階が途中なら、届いていない係数を見込む @test(jpegs_match_the_reference)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 走査の数はどの値でも
    #[flux_rs::spec(fn(&mut Self, u32))]
    pub(super) fn finish(&mut self, scans: u32) {
        let smooth = self.frame.progressive && self.unfinished();
        let lines = usize::from(self.frame.height).div_ceil(self.frame.finest().1.saturating_mul(8));
        for ((part, grid), plane) in self.frame.parts.iter().zip(&self.grids).zip(&mut self.planes) {
            let Some(quants) = &part.quants else { continue };
            let last = lines.saturating_sub(1);
            for line in 0..lines {
                // 終わりの単位の行の、絵の中の区画の行の数。
                let down = if line < last { part.down } else { part.high.saturating_sub(last.wrapping_mul(part.down)) };
                let latest = if line > self.good { part.before.map(|bits| if scans > 1 { bits } else { None }) } else { part.latest() };
                for y in 0..down {
                    let row = line.wrapping_mul(part.down).wrapping_add(y);
                    let mut blocks = grid.rows.get(row).cloned().unwrap_or_else(|| vec![[0; 64]; grid.stride]);
                    if smooth {
                        let place = line.wrapping_mul(down).wrapping_add(y);
                        let around = around(place, down.wrapping_mul(lines), row);
                        for (column, block) in blocks.iter_mut().enumerate().take(part.wide) {
                            let edge = part.wide.saturating_sub(1);
                            let columns = [
                                column.saturating_sub(2),
                                column.saturating_sub(1),
                                column,
                                column.saturating_add(1).min(edge),
                                column.saturating_add(2).min(edge),
                            ];
                            let mut levels = [0_i16; 25];
                            let spots = around.iter().flat_map(|&row| columns.map(|column| (row, column)));
                            for (to, spot) in levels.iter_mut().zip(spots) {
                                *to = grid.level(spot);
                            }
                            blocks::smooth(block, &levels, quants, &latest);
                        }
                    }
                    strip(&blocks, quants, (part.wide, part.side), plane);
                }
            }
        }
    }

    /// 届いていない係数を見込むか。
    ///
    /// # 契約
    /// - 後: 全ての部品の直流が届き、量子化の表の初めの 10 個が 0 でなく、初めの 9 個の交流のどれかが正確でなければ真 @test(jpegs_match_the_reference)
    ///
    /// 篩型で絞らない: 見出しはどの値でも
    #[flux_rs::spec(fn(&Self) -> bool)]
    fn unfinished(&self) -> bool {
        let ready = self.frame.parts.iter().all(|part| {
            let quants = part.quants.unwrap_or([0; 64]);
            part.known.first().is_some_and(Option::is_some)
                && ORDER.iter().take(10).all(|&at| quants.get(at).is_some_and(|&quant| quant != 0))
        });
        ready && self.frame.parts.iter().any(|part| part.known.iter().take(10).skip(1).any(|&bits| bits != Some(0)))
    }

    /// 標本から画素の行を作る。
    ///
    /// # 契約
    /// - 後: 標本の無い行は、どの部品も 128 の画素 @test(jpegs_match_the_reference)
    ///
    /// 篩型で絞らない: 見出しはどの値でも
    #[flux_rs::spec(fn(&Self, Colors) -> Rows)]
    pub(super) fn rows(&self, colors: Colors) -> Rows {
        let (across, down) = self.frame.finest();
        let unit = self.frame.unit;
        let [width, height] = [self.frame.width, self.frame.height].map(|side| usize::from(side).saturating_mul(unit).div_ceil(8));
        let mut rows = Rows::new(samples::pixels(colors, &vec![vec![128; width]; self.frame.parts.len()]));
        let extents: Vec<Extent> = self.frame.parts.iter().map(|part| Extent {
            width: usize::from(self.frame.width).saturating_mul(part.across.saturating_mul(part.side)).div_ceil(across.saturating_mul(8)),
            height: usize::from(self.frame.height).saturating_mul(part.down.saturating_mul(part.side)).div_ceil(down.saturating_mul(8)),
            across: across.saturating_mul(unit).checked_div(part.across.saturating_mul(part.side)).unwrap_or(1),
            down: down.saturating_mul(unit).checked_div(part.down.saturating_mul(part.side)).unwrap_or(1),
            blend: unit > 1,
        }).collect();
        // 標本のある行と、混ぜる隣の行まで。
        let held = self.planes.iter().zip(&extents).map(|(plane, extent)| {
            plane.samples.len().checked_div(plane.stride).unwrap_or(0).saturating_add(1).saturating_mul(extent.down)
        }).max().unwrap_or(0);
        for (y, at) in (0..height.min(held)).zip(0_u32..) {
            let parts: Vec<Vec<u8>> = self.planes.iter().zip(&extents).map(|(plane, &extent)| plane.spread(extent, y, width)).collect();
            rows.put(at, samples::pixels(colors, &parts));
        }
        rows
    }
}

/// 区画の一行の標本を足す。
///
/// # 契約
/// - 後: 標本が `wide` 個の区画の、一辺の標本の数の行だけ増える @test(jpegs_match_the_reference)
/// - 変える: plane
///
/// 篩型で絞らない: 区画はどの値でも
#[flux_rs::spec(fn(&[Block], &Quants, (usize, usize), &mut Plane))]
fn strip(blocks: &[Block], quants: &Quants, (wide, side): (usize, usize), plane: &mut Plane) {
    let start = plane.samples.len();
    plane.samples.resize(start.saturating_add(wide.saturating_mul(side).saturating_mul(side)), 128);
    for (column, block) in blocks.iter().enumerate().take(wide) {
        let rows = plane.samples.get_mut(start..).unwrap_or(&mut []).chunks_exact_mut(wide.saturating_mul(side).max(1));
        for (to, from) in rows.zip(blocks::samples(block, quants, side).as_chunks::<8>().0) {
            for (to, from) in to.iter_mut().skip(column.saturating_mul(side)).take(side).zip(from) {
                *to = *from;
            }
        }
    }
}

/// 上下 2 行ずつの区画の行。`place` は絵の端を見るための番目、`count` はその数、`row` は置き場所の行。
///
/// # 契約
/// - 後: 絵の端を越える行は、内側の近い行 @test(jpegs_match_the_reference)
///
/// 篩型で絞らない: 番目はどの値でも
#[flux_rs::spec(fn(usize, usize, usize) -> [usize; 5])]
const fn around(place: usize, count: usize, row: usize) -> [usize; 5] {
    let above = if place > 0 { row.wrapping_sub(1) } else { row };
    let higher = if place > 1 { row.wrapping_sub(2) } else { above };
    let below = if place.saturating_add(1) < count { row.wrapping_add(1) } else { row };
    let lower = if place.saturating_add(2) < count { row.wrapping_add(2) } else { below };
    [higher, above, row, below, lower]
}
