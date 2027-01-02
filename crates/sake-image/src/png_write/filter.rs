//! 行のフィルター。8 ビット未満とパレットは掛けない。他は、差を符号付きの値と見た絶対値の和が一番小さいもの (同じなら番号の
//! 小さいもの)。Windows は Paeth の和にだけ、一行のバイト数の 4 倍を足して比べる。

use sake_save::Save;

use super::deflate::Effort;
use super::{Filtering, Sample};

/// 掛けるフィルターの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Filter {
    /// 掛けない。
    None,
    /// 左との差。
    Sub,
    /// 上との差。
    Up,
    /// 左と上の平均との差。
    Average,
    /// Paeth の予測との差。
    Paeth,
}

impl Filter {
    const fn code(self) -> u8 {
        match self {
            Filter::None => 0,
            Filter::Sub => 1,
            Filter::Up => 2,
            Filter::Average => 3,
            Filter::Paeth => 4,
        }
    }

    /// 左の値 `left`、上の値 `up`、左上の値 `corner` から見た差。
    fn apply(self, value: u8, left: u8, up: u8, corner: u8) -> u8 {
        let predicted = match self {
            Filter::None => 0,
            Filter::Sub => left,
            Filter::Up => up,
            Filter::Average => left.midpoint(up),
            Filter::Paeth => paeth(left, up, corner),
        };
        value.wrapping_sub(predicted)
    }
}

/// 左・上・左上のうち、`left + up - corner` に一番近い値 (同じなら左、上の順)。
fn paeth(left: u8, up: u8, corner: u8) -> u8 {
    let [a, b, c] = [left, up, corner].map(i16::from);
    let guess = a.saturating_add(b).saturating_sub(c);
    let [near_a, near_b, near_c] = [a, b, c].map(|value| guess.abs_diff(value));
    if near_a <= near_b && near_a <= near_c {
        left
    } else if near_b <= near_c {
        up
    } else {
        corner
    }
}

/// 行 `line` の上が `above` の行の、フィルター `filter` を掛けた値。`step` は 1 画素のバイト数。
fn filtered<'a>(filter: Filter, line: &'a [u8], above: &'a [u8], step: usize) -> impl Iterator<Item = u8> + 'a {
    let lefts = core::iter::repeat_n(0, step).chain(line.iter().copied());
    let corners = core::iter::repeat_n(0, step).chain(above.iter().copied());
    line.iter().zip(above).zip(lefts).zip(corners).map(move |(((&value, &up), left), corner)| filter.apply(value, left, up, corner))
}

/// 掛けた行の重さ。
fn weight(values: impl Iterator<Item = u8>) -> u64 {
    values.map(|value| u64::from(value.cast_signed().unsigned_abs())).sum()
}

/// Windows が比べる前に、掛けた行の和へ足す分。
fn penalty(filter: Filter, row: usize) -> u64 {
    match filter {
        Filter::Paeth => sake_num::len64(row).saturating_mul(4),
        Filter::None | Filter::Sub | Filter::Up | Filter::Average => 0,
    }
}

/// `row` バイトずつの行 `rows` の前にフィルターの番号を付け、掛けた値にする。`above` は直前の行 (最初は 0) で、最後の行に替わる。
pub(super) fn rows(rows: &[u8], above: &mut Vec<u8>, (sample, effort, filtering): (Sample, Effort, Filtering)) -> Vec<u8> {
    let (first, adaptive) = match filtering {
        Filtering::Fixed(filter) => (filter, false),
        Filtering::Every => (Filter::None, true),
        Filtering::Adaptive | Filtering::Off => (Filter::None, matches!(effort, Effort::Filtered)),
    };
    let step = if sample.bits() <= 8 { 1 } else { sake_num::host_len(sample.bits().div_ceil(8)) };
    let row = above.len().max(1);
    let mut out = Vec::with_capacity(rows.len().saturating_add(rows.len().div_ceil(row)));
    for line in rows.chunks_exact(row) {
        let mut best = first;
        if adaptive {
            let mut lightest = weight(filtered(Filter::None, line, above, step));
            for filter in [Filter::Sub, Filter::Up, Filter::Average, Filter::Paeth] {
                let heavy = weight(filtered(filter, line, above, step)).saturating_add(penalty(filter, line.len()));
                if heavy < lightest {
                    (best, lightest) = (filter, heavy);
                }
            }
        }
        out.push(best.code());
        out.extend(filtered(best, line, above, step));
        above.clear();
        above.extend_from_slice(line);
    }
    out
}
