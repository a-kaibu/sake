//! Adam7 の飛び越し: 全ての行を持ち、七回の小さい絵に分けて、それぞれを上の行が 0 の絵としてフィルターを掛ける。
//! 8 ビット未満の画素では、回の行の最後のバイトの余りの位置に、幅の先にある元の行の余りのビットが同じ間隔で入る。
//!
//! 全て Windows 実機 (guest/wicencpopt.golden) で測った。

use sake_num::{Clamped as _, host_len};
use sake_save::Save;

use super::deflate::Effort;
use super::{Filtering, Sample, filter, row_length};

/// 一つの回の、左上の位置と横と縦の間隔。
#[derive(Clone, Copy)]
struct Grid {
    left: u32,
    top: u32,
    across: u32,
    down: u32,
}

const fn grid(left: u32, top: u32, across: u32, down: u32) -> Grid {
    Grid { left, top, across, down }
}

const PASSES: [Grid; 7] = [grid(0, 0, 8, 8), grid(4, 0, 8, 8), grid(0, 4, 4, 8), grid(2, 0, 4, 4), grid(0, 2, 2, 4), grid(1, 0, 2, 2), grid(0, 1, 1, 2)];

/// 画素のある回の、位置と大きさと行のバイト数。
#[derive(Clone, Copy)]
struct Pass {
    grid: Grid,
    width: u32,
    height: u32,
    row: usize,
}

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

    /// 回 `grid` の画素があれば、その大きさと行のバイト数。
    fn pass(&self, grid: Grid) -> Option<Pass> {
        let width = self.width.saturating_sub(grid.left).div_ceil(grid.across);
        let height = self.height.saturating_sub(grid.top).div_ceil(grid.down);
        if height == 0 {
            return None;
        }
        let row = row_length(width, self.sample)?;
        Some(Pass { grid, width, height, row })
    }

    /// Windows (libpng) が圧縮の窓を選ぶバイト数: 6 回目までの、フィルターの番号を含むバイト数。画素の半分を持つ 7 回目は
    /// 数えない。
    pub(super) fn window_length(&self) -> Option<usize> {
        let mut total = 0_usize;
        for &grid in PASSES.iter().take(6) {
            if let Some(pass) = self.pass(grid) {
                total = total.checked_add(pass.row.checked_add(1)?.checked_mul(host_len(pass.height))?)?;
            }
        }
        Some(total)
    }

    /// 全ての回を順に、フィルターを掛けた行にする。
    pub(super) fn filtered(&mut self, choice: (Sample, Effort, Filtering)) -> Option<Vec<u8>> {
        let stride = row_length(self.width, self.sample)?;
        let mut out = Vec::new();
        for &grid in &PASSES {
            if let Some(pass) = self.pass(grid) {
                let narrow = self.narrowed(pass, stride);
                let mut above = vec![0; pass.row];
                out.extend(filter::rows(&narrow, &mut above, choice));
            }
        }
        self.rows = Vec::new();
        Some(out)
    }

    /// 回 `pass` の行を、`stride` バイトずつの受け取った行から集める。
    fn narrowed(&self, pass: Pass, stride: usize) -> Vec<u8> {
        let mut narrow = Vec::new();
        for line in self.rows.chunks_exact(stride).skip(host_len(pass.grid.top)).step_by(host_len(pass.grid.down)) {
            picked(&mut narrow, pass, line, self.sample.bits());
        }
        narrow
    }
}

/// 行 `line` の回 `pass` の画素 (一画素 `bits` ビット、上の桁から詰める) を、回の一行にして `out` に足す。
fn picked(out: &mut Vec<u8>, pass: Pass, line: &[u8], bits: u32) {
    let (first, across) = (pass.grid.left, host_len(pass.grid.across));
    if bits >= 8 {
        let step = host_len(bits >> 3);
        for column in (first..).step_by(across).take(host_len(pass.width)) {
            out.extend(line.iter().skip(host_len(column).saturating_mul(step)).take(step));
        }
        return;
    }
    let start = out.len();
    out.resize(start.saturating_add(pass.row), 0);
    // 8 ビット未満は 1・2・4 ビットで、1 バイトの画素の数は 2 の累乗。
    let shift = 3_u32.saturating_sub(bits.trailing_zeros());
    let inside = (1_u32 << shift).saturating_sub(1);
    let high = |column: u32| 8_u32.saturating_sub(bits).saturating_sub((column & inside).saturating_mul(bits));
    let mut column = first;
    for slot in 0..u32::clamped(pass.row) << shift {
        let Some(&value) = line.get(host_len(column >> shift)) else { break };
        let cell = (value >> high(column)) & (u8::MAX >> 8_u32.saturating_sub(bits));
        if let Some(byte) = out.get_mut(start.saturating_add(host_len(slot >> shift))) {
            *byte |= cell << high(slot);
        }
        column = column.saturating_add(pass.grid.across);
    }
}
