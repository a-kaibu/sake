//! 行のフィルター。8 ビット未満とパレットは掛けない。他は None・Sub・Up・Average の中で、差を符号付きの値と見た絶対値の和が
//! 一番小さいもの (同じなら番号の小さいもの)。Windows は Paeth を使わない。

use super::Sample;
use super::deflate::Effort;

/// 掛けるフィルターの種類。
#[derive(Clone, Copy, Debug)]
enum Filter {
    None,
    Sub,
    Up,
    Average,
}

impl Filter {
    const fn code(self) -> u8 {
        match self {
            Filter::None => 0,
            Filter::Sub => 1,
            Filter::Up => 2,
            Filter::Average => 3,
        }
    }

    /// 左の値 `left` と上の値 `up` から見た差。
    const fn apply(self, value: u8, left: u8, up: u8) -> u8 {
        let predicted = match self {
            Filter::None => 0,
            Filter::Sub => left,
            Filter::Up => up,
            Filter::Average => left.midpoint(up),
        };
        value.wrapping_sub(predicted)
    }
}

/// 行 `line` の上が `above` の行の、フィルター `filter` を掛けた値。`step` は 1 画素のバイト数。
fn filtered<'a>(filter: Filter, line: &'a [u8], above: &'a [u8], step: usize) -> impl Iterator<Item = u8> + 'a {
    let lefts = core::iter::repeat_n(0, step).chain(line.iter().copied());
    line.iter().zip(above).zip(lefts).map(move |((&value, &up), left)| filter.apply(value, left, up))
}

/// 掛けた行の重さ。
fn weight(values: impl Iterator<Item = u8>) -> u64 {
    values.map(|value| u64::from(value.cast_signed().unsigned_abs())).sum()
}

/// `row` バイトずつの行 `rows` の前にフィルターの番号を付け、掛けた値にする。`above` は直前の行 (最初は 0) で、最後の行に替わる。
pub(super) fn rows(rows: &[u8], above: &mut Vec<u8>, sample: Sample) -> Vec<u8> {
    let adaptive = matches!(sample.effort(), Effort::Filtered);
    let step = if sample.bits() <= 8 { 1 } else { sake_num::host_len(sample.bits().div_ceil(8)) };
    let row = above.len().max(1);
    let mut out = Vec::with_capacity(rows.len().saturating_add(rows.len().div_ceil(row)));
    for line in rows.chunks_exact(row) {
        let mut best = Filter::None;
        if adaptive {
            let mut lightest = weight(filtered(Filter::None, line, above, step));
            for filter in [Filter::Sub, Filter::Up, Filter::Average] {
                let heavy = weight(filtered(filter, line, above, step));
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
