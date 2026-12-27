//! 行の幅を足し合わせて、目標の幅に合わせる。

use super::*;

/// 字を足すだけの行で、並びの中の字を配る値。
#[derive(Clone, Copy, Debug)]
pub(super) struct Sums {
    /// 並びの中の字の数。
    letters: i64,
    /// 空白の数。
    blanks: i64,
    /// 空白の連なりの数。
    runs: i64,
    /// 空白の測った幅の和 (設計の単位)。
    blank_nominal: i64,
    /// 空白の送り幅の画素の 1/16 の和。
    blank_stepped: i64,
    /// 全ての字の測った幅の和 (設計の単位)。
    nominal: i64,
    /// 全ての字の送り幅の画素の 1/16 の和。
    stepped: i64,
}

/// 字 `cells` の範囲 `inside` の和。
///
/// # 契約
/// - 後: 範囲の字の和 @test(sake::guests gdippace::the_default_host_matches_windows)
pub(super) fn sums(cells: &[Cell], inside: Range<usize>) -> Sums {
    let mut sum = Sums { letters: 0, blanks: 0, runs: 0, blank_nominal: 0, blank_stepped: 0, nominal: 0, stepped: 0 };
    let mut after_blank = false;
    for cell in cells.iter().take(inside.end).skip(inside.start) {
        let stepped = i64::from(cell.step).saturating_mul(SIXTEENTH);
        sum.letters = sum.letters.saturating_add(1);
        sum.nominal = sum.nominal.saturating_add(cell.nominal);
        sum.stepped = sum.stepped.saturating_add(stepped);
        if cell.blank {
            sum.blanks = sum.blanks.saturating_add(1);
            sum.blank_nominal = sum.blank_nominal.saturating_add(cell.nominal);
            sum.blank_stepped = sum.blank_stepped.saturating_add(stepped);
            sum.runs = sum.runs.saturating_add(i64::from(!after_blank));
        }
        after_blank = cell.blank;
    }
    sum
}

/// 空白でない字の間と、空白への配り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Share {
    /// 空白を均した幅 (画素の 1/256) にし、他は送り幅のまま。
    Even {
        /// 空白一つの幅。
        blank: i64,
    },
    /// 空白を決めた画素の幅にし、残りを字の後ろに配る。
    Spread {
        /// 空白一つの幅の画素の数。
        blank: i64,
        /// 字の後ろに足す画素の数。
        each: i64,
        /// この数より後の字には `extra` も足す。
        after: i64,
        /// 余りの 1 画素 (-1・0・1)。
        extra: i64,
    },
}

impl Fit {
    /// 配る余り `rest` 画素を、和 `sum` の並びに配る。
    ///
    /// # 契約
    /// - 後: 空白の測った幅より少ない余りで、空白の幅が下限を下回らなければ空白を均す。他は空白を決めた幅にして、残りを空白の直前でない、
    ///   終わりの字でない字の後ろに配る @test(sake::guests gdippace::the_default_host_matches_windows) @test(sake::guests gdiptail::the_default_host_matches_windows)
    fn share(self, sum: &Sums, rest: i64) -> Share {
        let spaces = sum.blank_nominal.saturating_mul(self.scale).saturating_add(ONE_PIXEL / 2) / ONE_PIXEL;
        let sixth = self.upm.saturating_mul(self.scale).saturating_add(5 * ONE_PIXEL) / (6 * ONE_PIXEL);
        let floor = sixth.saturating_mul(sum.blanks).max(spaces / 2).saturating_sub(spaces);
        if rest <= spaces && rest >= floor && sum.blanks > 0 {
            let all = rest.saturating_mul(SIXTEENTH).saturating_add(sum.blank_stepped).saturating_mul(SIXTEENTH);
            return Share::Even { blank: all.checked_div(sum.blanks).absent(Absent::Empty, 0) };
        }
        let (blank, mut rest) = if sum.blanks == 0 {
            (0, rest)
        } else {
            let blank = if rest < 0 { sixth } else { spaces.saturating_mul(2).checked_div(sum.blanks).absent(Absent::Empty, 0) };
            (blank, rest.saturating_add(sum.blank_stepped / SIXTEENTH).saturating_sub(blank.saturating_mul(sum.blanks)))
        };
        let gaps = sum.letters.saturating_sub(sum.blanks).saturating_sub(sum.runs).saturating_sub(1);
        if gaps <= 0 {
            let blank = if sum.blanks > 0 { blank.saturating_add(rest.checked_div(sum.blanks).absent(Absent::Empty, 0)) } else { blank };
            return Share::Spread { blank, each: 0, after: 0, extra: 0 };
        }
        let each = rest.checked_div(gaps).absent(Absent::Empty, 0);
        rest = rest.checked_rem(gaps).absent(Absent::Empty, 0);
        let (after, extra) = match rest.signum() {
            -1 => (rest.saturating_add(gaps), -1),
            1 => (gaps.saturating_sub(rest), 1),
            _ => (gaps, 0),
        };
        Share::Spread { blank, each, after, extra }
    }
}

/// 字を足すだけの行の、一字ごとの幅の画素の数。
///
/// gdiplus.dll の FastTextImager の整数の計算 (docs/measured/gdiplus.md)。
///
/// # 契約
/// - 後: 測った幅の和と送り幅の和の差の画素の数のうち `limit` まで詰める分と 1 em まで広げる分を `absorbed` にし、残りを配る
///   @test(sake::guests gdippace::the_default_host_matches_windows) @test(sake::guests gdiptail::the_default_host_matches_windows) @test(sake::guests gdipstr::the_default_host_matches_windows)
#[must_use]
pub fn fit_summed(cells: &[Cell], fit: Fit) -> Fitted {
    let mut widths: Vec<i64> = cells.iter().map(|cell| i64::from(cell.step)).collect();
    let inside = inner(cells);
    let sum = sums(cells, inside.clone());
    let measured = sum.nominal.saturating_mul(fit.scale) / TO_SIXTEENTHS;
    let delta = measured.saturating_sub(sum.stepped).saturating_add(SIXTEENTH / 2) / SIXTEENTH;
    let cap = fit.upm.saturating_mul(fit.scale) / ONE_PIXEL;
    let absorbed = match delta.signum() {
        -1 => delta.max(fit.limit.saturating_neg()),
        1 => delta.min(cap),
        _ => 0,
    };
    let (absorbed, rest) = match fit.room {
        Some(most) => {
            let used = widths.iter().take(inside.end).skip(inside.start).fold(0_i64, |sum, step| sum.saturating_add(*step));
            (0, if most < used { most.saturating_sub(used) } else { delta.saturating_sub(cap).max(0) })
        }
        None => (absorbed, delta.saturating_sub(absorbed)),
    };
    if rest == 0 || sum.letters <= 1 {
        return Fitted { widths, absorbed };
    }
    let share = fit.share(&sum, rest);
    let (mut along, mut placed, mut joined) = (0_i64, 0_i64, 0_i64);
    let followers = cells.iter().take(inside.end).skip(1).map(|cell| cell.blank).chain(std::iter::once(true));
    let mut followers = followers.skip(inside.start);
    for (cell, width) in cells.iter().zip(widths.iter_mut()).take(inside.end).skip(inside.start) {
        let next_blank = followers.next() != Some(false);
        match share {
            Share::Even { blank } => {
                along = along.saturating_add(if cell.blank { blank } else { i64::from(cell.step).saturating_mul(FINEST) });
                let at = floor_div(along.saturating_add(FINEST / 2), FINEST);
                *width = at.saturating_sub(placed);
                placed = at;
            }
            Share::Spread { blank, each, after, extra } => {
                if cell.blank {
                    *width = blank;
                } else if !next_blank {
                    *width = width.saturating_add(each).saturating_add(if joined >= after { extra } else { 0 });
                    joined = joined.saturating_add(1);
                }
            }
        }
    }
    Fitted { widths, absorbed }
}
