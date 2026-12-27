//! 縮尺を変える一回の読み。

use super::*;

/// 出力の一部。源の [`Part::reads`] の画素と、前の写しから残る行から作る。
#[derive(Debug)]
pub struct Part<'a> {
    pub(super) scaler: &'a Scaler,
    /// 作る出力の矩形。
    pub(super) shown: Rect,
    /// 読む源の、横の初めと終わりの番目。
    pub(super) columns: (u32, u32),
    pub(super) order: Order,
    pub(super) plan: Plan,
}

impl Part<'_> {
    /// 読む源の矩形の順。どれも一行。
    ///
    /// # 契約
    /// - 後: 源に収まる、一行ずつの矩形。同じ行を二度読むこともあり、全ての行が残っていれば空 @test(parts_are_parts_of_the_whole) @test(rows_are_read_in_the_order_of_windows)
    #[must_use]
    pub fn reads(&self) -> Vec<Rect> {
        let (first, last) = self.columns;
        let mut reads = Vec::with_capacity(self.order.reads.len());
        for &y in &self.order.reads {
            reads.push(Rect { x: first, y, size: Size { width: last.wrapping_sub(first).wrapping_add(1), height: 1 } });
        }
        reads
    }

    /// [`Part::reads`] の初めの `read` 行だけで作り終える、出力の初めからの行の数。
    ///
    /// # 契約
    /// - 後: 読めていない行を使う初めの出力の行の番目 @test(sake::guests wicguestscale::the_default_host_matches_windows)
    #[must_use]
    pub fn completed(&self, read: usize) -> u32 {
        let mut rows = 0_u32;
        for placed in &self.order.placed {
            if placed.from.iter().any(|from| matches!(*from, order::Origin::Read(at) if at >= read)) {
                break;
            }
            rows = rows.saturating_add(1);
        }
        rows
    }

    /// 源の [`Part::reads`] の順の詰めた行 `read` と、残る行 `held` から、出力の画素を作る。
    ///
    /// # 契約
    /// - 前: `held` は [`Scaler::part`] に渡したもの @caller
    /// - 後: 答える形式で行ごとに詰めた画素。足りない源の画素は 0 とみなす。`held` は次の写しへ残る行になる @test(pictures_match_the_measured_rules) @test(parts_are_parts_of_the_whole) @test(kept_rows_show_the_old_pixels)
    #[must_use]
    #[flux_rs::spec(fn(&Self, &mut Held, Vec<Vec<u8>>) -> Vec<u8>)]
    pub fn pixels(&self, held: &mut Held, read: Vec<Vec<u8>>) -> Vec<u8> {
        let scaler = self.scaler;
        let Rect { x, y, size } = self.shown;
        let (left, right) = self.columns;
        let before = held.rows();
        let read: Vec<Rc<[u8]>> = read.into_iter().map(Rc::from).collect();
        held.turned(&self.order, (x, size.width), y.wrapping_add(size.height), (&before, &read));
        let mut rows = Vec::with_capacity(before.len().saturating_add(read.len()));
        for line in before.iter().chain(&read) {
            rows.push(self.values(line, right.wrapping_sub(left).wrapping_add(1)));
        }
        let rows = Lines { rows: &rows, held: before.len(), left };
        let made = match &self.plan {
            Plan::Taken(across) => self.taken(&rows, across),
            Plan::Fixed(across, down, steep) => self.fixed(&rows, across, down, *steep),
            Plan::Float(across, down, lanes) => self.float(&rows, across, down, *lanes),
        };
        let answer = Row::new(scaler.out.to(), size.width);
        let mut out = Vec::new();
        for samples in &made {
            let mut row = vec![0; answer.bytes];
            scaler.out.row(size.width, &scaler.layout.write(samples), &mut row);
            out.extend_from_slice(&row);
        }
        out
    }

    /// 幅 `width` の源の行 `line` の、計算する形式の値。
    ///
    /// # 契約
    /// - 後: 値の並び @test(pictures_match_the_measured_rules)
    pub(super) fn values(&self, line: &[u8], width: u32) -> Vec<u16> {
        let scaler = self.scaler;
        let mut row = vec![0; Row::new(scaler.into.to(), width).bytes];
        scaler.into.row(width, line, &mut row);
        let mut samples = Vec::new();
        scaler.layout.read(&row, &mut samples);
        samples
    }

    /// 最近傍の行。
    ///
    /// # 契約
    /// - 後: 番目の画素をそのまま並べた行 @test(pictures_match_the_measured_rules)
    pub(super) fn taken(&self, rows: &Lines<'_>, across: &[u32]) -> Vec<Vec<u16>> {
        let channels = self.scaler.layout.channels;
        let mut made = Vec::with_capacity(self.order.placed.len());
        for placed in &self.order.placed {
            let row = line(rows.rows, rows.at(placed, 0));
            let mut samples = Vec::with_capacity(across.len().wrapping_mul(channels));
            for &x in across {
                for channel in 0..channels {
                    samples.push(sample(row, x.wrapping_sub(rows.left), channels, channel));
                }
            }
            made.push(samples);
        }
        made
    }

    /// 線形と三次の行: 横も縦も切り捨てて 0 から 255 で止める。
    ///
    /// # 契約
    /// - 後: 横は重さの和 (線形は 256、三次は 65536 が 1)。縦は、三次なら半分に切り捨てた重さと値の積を一つずつ 8192 で切り捨てて足し、4 で割る @test(pictures_match_the_measured_rules)
    pub(super) fn fixed(&self, rows: &Lines<'_>, across: &[[Tap<i32>; 4]], down: &[[Tap<i32>; 4]], steep: bool) -> Vec<Vec<u16>> {
        let channels = self.scaler.layout.channels;
        let shift = if steep { 16 } else { 8 };
        let mut middle = Vec::with_capacity(rows.rows.len());
        for row in rows.rows {
            let mut sums = Vec::with_capacity(across.len().wrapping_mul(channels));
            for taps in across {
                for channel in 0..channels {
                    let mut sum = 0_i32;
                    for tap in taps {
                        let value = i32::from(sample(row, tap.at.wrapping_sub(rows.left), channels, channel));
                        sum = sum.wrapping_add(tap.weight.wrapping_mul(value));
                    }
                    sums.push(byte(held(sum >> shift)));
                }
            }
            middle.push(sums);
        }
        let mut made = Vec::with_capacity(down.len());
        for (taps, placed) in down.iter().zip(&self.order.placed) {
            let mut samples = vec![0_i32; across.len().wrapping_mul(channels)];
            for (slot, tap) in taps.iter().enumerate() {
                let row = line(&middle, rows.at(placed, slot));
                for (sum, &value) in samples.iter_mut().zip(row) {
                    let value = i32::from(value);
                    let part = if steep { (tap.weight >> 1).wrapping_mul(value) >> 13 } else { tap.weight.wrapping_mul(value) };
                    *sum = sum.wrapping_add(part);
                }
            }
            let mut row = Vec::with_capacity(samples.len());
            for sum in samples {
                row.push(byte(held(if steep { sum >> 2 } else { sum >> 8 })));
            }
            made.push(row);
        }
        made
    }

    /// 面積の平均と高品質の三次の行: 横も縦も単精度で足し、終わりに一度だけ丸める。
    ///
    /// # 契約
    /// - 後: 横の和を縦の順に足して [`rounded`] で整数にした値 @test(pictures_match_the_measured_rules)
    pub(super) fn float(&self, rows: &Lines<'_>, across: &[Vec<Tap<f32>>], down: &[Vec<Tap<f32>>], lanes: bool) -> Vec<Vec<u16>> {
        let Layout { channels, wide, .. } = self.scaler.layout;
        let top = if wide { u16::MAX } else { 255 };
        let mut middle = Vec::with_capacity(rows.rows.len());
        for row in rows.rows {
            let mut sums = Vec::with_capacity(across.len().wrapping_mul(channels));
            for taps in across {
                for channel in 0..channels {
                    sums.push(summed(taps, rows.left, row, channels, channel, lanes));
                }
            }
            middle.push(sums);
        }
        let mut made = Vec::with_capacity(down.len());
        for (taps, placed) in down.iter().zip(&self.order.placed) {
            let mut samples = vec![0.0_f32; across.len().wrapping_mul(channels)];
            for tap in taps {
                let row = line(&middle, rows.at(placed, index(tap.at.wrapping_sub(placed.first))));
                for (sum, &value) in samples.iter_mut().zip(row) {
                    *sum += tap.weight * value;
                }
            }
            let mut row = Vec::with_capacity(samples.len());
            for sum in samples {
                row.push(rounded(sum, top));
            }
            made.push(row);
        }
        made
    }
}
