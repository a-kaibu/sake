//! Adam7 の飛び越し: 全ての行を持ち、七回の小さい絵に分けて、それぞれを上の行が 0 の絵としてフィルターを掛ける。
//! 8 ビット未満の画素では、回の行の最後のバイトの余りの位置に、幅の先にある元の行の余りのビットが同じ間隔で入る。
//!
//! 全て Windows 実機 (guest/wicencpopt.golden) で測った。

use sake_num::{Absent, Clamped as _, OrAbsent as _, host_len};
use sake_save::Save;

use super::deflate::Effort;
use super::{Filtering, Sample, filter, row_length};

/// 七回の、左上の位置と横と縦の間隔。
const PASSES: [[u32; 4]; 7] = [[0, 0, 8, 8], [4, 0, 8, 8], [0, 4, 4, 8], [2, 0, 4, 4], [0, 2, 2, 4], [1, 0, 2, 2], [0, 1, 1, 2]];

/// 飛び越す絵の、受け取った行。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) struct Interlaced {
    width: u32,
    height: u32,
    sample: Sample,
    rows: Vec<u8>,
}

impl Interlaced {
    pub(super) const fn new(width: u32, height: u32, sample: Sample) -> Self {
        Interlaced { width, height, sample, rows: Vec::new() }
    }

    pub(super) fn hold(&mut self, rows: &[u8]) {
        self.rows.extend_from_slice(rows);
    }

    /// 画素のある回の、位置と間隔と大きさと行のバイト数。
    fn passes(&self) -> impl Iterator<Item = ([u32; 4], [u32; 2], usize)> + '_ {
        PASSES.iter().filter_map(|&pass @ [x, y, across, down]| {
            let size = [self.width.saturating_sub(x).div_ceil(across), self.height.saturating_sub(y).div_ceil(down)];
            let [width, height] = size;
            (height != 0).then(|| row_length(width, self.sample).map(|row| (pass, size, row)))?
        })
    }

    /// Windows (libpng) が圧縮の窓を選ぶバイト数: 6 回目までの、フィルターの番号を含むバイト数。画素の半分を持つ 7 回目は
    /// 数えない。
    pub(super) fn window_length(&self) -> Option<usize> {
        self.passes().filter(|&([_, y, ..], ..)| y != 1).try_fold(0_usize, |total, (_, [_, height], row)| total.checked_add(row.checked_add(1)?.checked_mul(host_len(height))?))
    }

    /// 全ての回を順に、フィルターを掛けた行にする。
    pub(super) fn filtered(&mut self, choice: (Sample, Effort, Filtering)) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        let stride = row_length(self.width, self.sample)?;
        for ([x, y, across, down], [width, _], row) in self.passes() {
            let mut narrow = Vec::new();
            let lines = self.rows.chunks_exact(stride).skip(host_len(y)).step_by(host_len(down));
            for line in lines {
                picked(&mut narrow, row, line, self.sample.bits(), (x, across, width));
            }
            let mut above = vec![0; row];
            out.extend(filter::rows(&narrow, &mut above, choice));
        }
        self.rows = Vec::new();
        Some(out)
    }
}

/// 行 `line` の `first` 列目から `across` 列おきの `width` 画素 (一画素 `bits` ビット、上の桁から詰める) を、`row` バイトの行に
/// して `out` に足す。
fn picked(out: &mut Vec<u8>, row: usize, line: &[u8], bits: u32, (first, across, width): (u32, u32, u32)) {
    let start = out.len();
    if bits >= 8 {
        let step = host_len(bits >> 3);
        for column in (first..).step_by(host_len(across)).take(host_len(width)) {
            out.extend(line.iter().skip(host_len(column).saturating_mul(step)).take(step));
        }
        return;
    }
    out.resize(start.saturating_add(row), 0);
    // 8 ビット未満は 1・2・4 ビットで、1 バイトの画素の数は 2 の累乗。
    let shift = 3_u32.saturating_sub(bits.trailing_zeros());
    let inside = (1_u32 << shift).saturating_sub(1);
    let high = |column: u32| 8_u32.saturating_sub(bits).saturating_sub((column & inside).saturating_mul(bits));
    let slots = (0..u32::clamped(row) << shift).zip((first..).step_by(host_len(across)));
    for (slot, column) in slots.take_while(|&(_, column)| host_len(column >> shift) < line.len()) {
        let value = line.get(host_len(column >> shift)).copied().absent(Absent::PastEnd, 0);
        let cell = (value >> high(column)) & (u8::MAX >> 8_u32.saturating_sub(bits));
        if let Some(byte) = out.get_mut(start.saturating_add(host_len(slot >> shift))) {
            *byte |= cell << high(slot);
        }
    }
}
