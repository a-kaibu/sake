//! 段階のある JPEG の走査を libjpeg と同じ順にビットを読んで越え、最後の走査の MCU の行の終わりを求める。

use sake_num::{Absent, OrAbsent};

use super::super::{Bits, Stop, Table};
use super::Plan;
use super::walk::{Scan, Whole};

/// 最後の走査の MCU の行ごとの終わりの位置を求める。
pub(super) fn planned(data: &[u8], whole: &Whole) -> Result<Plan, Stop> {
    let shapes: Vec<u8> = whole.parts.iter().map(|&(_, shape)| shape).collect();
    let down = match shapes.as_slice() {
        [0x11] | [0x11 | 0x21, 0x11, 0x11] => 1_u32,
        [0x22, 0x11, 0x11] => 2,
        _ => return Err(Stop::Unmeasured),
    };
    let &(luma, _) = whole.parts.first().ok_or(Stop::Unmeasured)?;
    let last = whole.scans.last().ok_or(Stop::Unmeasured)?;
    let alone = |scan: &Scan| matches!(scan.parts.as_slice(), &[(id, _)] if id == luma) && scan.band.0 > 0;
    if !alone(last) {
        return Err(Stop::Unmeasured);
    }
    let (wide, high) = (whole.head.across.div_ceil(8), whole.head.height.div_ceil(8));
    let blocks = wide.checked_mul(high).and_then(|blocks| usize::try_from(blocks).ok()).ok_or(Stop::Unmeasured)?;
    let mut marks = Vec::new();
    marks.try_reserve(blocks).map_err(|_| Stop::Unmeasured)?;
    marks.resize(blocks, 0_u64);
    let row = usize::try_from(wide).map_err(|_| Stop::Unmeasured)?;
    let mut rows = Vec::new();
    for scan in &whole.scans {
        if alone(scan) {
            rows = walked(data, scan, &mut marks, row)?;
        }
    }
    let mut ends = Vec::new();
    let mut line = 0_u32;
    for &end in &rows {
        line = line.saturating_add(1);
        if line.is_multiple_of(down) || line == high {
            ends.push(end);
        }
    }
    Ok(Plan { ends, height: whole.head.height, side: down.saturating_mul(8), context: down == 2 })
}

/// 輝度の交流の走査 `scan` のブロックを読み越え、ブロックの横の列 (`row` 個) ごとの終わりの位置を返す。
fn walked(data: &[u8], scan: &Scan, marks: &mut [u64], row: usize) -> Result<Vec<u64>, Stop> {
    let &[(_, table)] = scan.parts.as_slice() else { return Err(Stop::Unmeasured) };
    let table = scan.runs.get(table).ok_or(Stop::Unmeasured)?;
    let mut reader = Reader { data, bits: Bits { at: scan.start, ..Bits::default() }, table, over: 0 };
    let (from, to) = scan.band;
    let (from, to) = (u32::from(from), u32::from(to));
    let mut ends = Vec::new();
    for line in marks.chunks_mut(row.max(1)) {
        for mask in line {
            if scan.refines {
                reader.refined(mask, from, to)?;
            } else {
                reader.first(mask, from, to)?;
            }
        }
        ends.push(reader.bits.at);
    }
    Ok(ends)
}

/// 係数 `k` の印。
fn bit(k: u32) -> u64 {
    1_u64.checked_shl(k).absent(Absent::PastEnd, 0)
}

/// 一つの走査の読み手。
struct Reader<'data> {
    data: &'data [u8],
    bits: Bits,
    table: &'data Table,
    /// 残りの、係数の無いブロックの数。
    over: u32,
}

impl Reader<'_> {
    fn symbol(&mut self) -> Result<u8, Stop> {
        self.bits.symbol(self.data, true, self.table)
    }

    fn take(&mut self, count: u32) -> Result<u32, Stop> {
        self.bits.take(self.data, true, count)
    }

    /// ブロックの係数 `from` から `to` を初めて読む走査。`mask` は 0 でなくなった係数。
    fn first(&mut self, mask: &mut u64, from: u32, to: u32) -> Result<(), Stop> {
        if self.over > 0 {
            self.over = self.over.saturating_sub(1);
            return Ok(());
        }
        let mut k = from;
        while k <= to {
            let code = self.symbol()?;
            let (run, size) = (u32::from(code >> 4), u32::from(code & 15));
            if size != 0 {
                k = k.saturating_add(run);
                self.take(size)?;
                *mask |= bit(k);
            } else if run == 15 {
                k = k.saturating_add(15);
            } else {
                let more = self.take(run)?;
                self.over = (1_u32 << run).saturating_add(more).saturating_sub(1);
                break;
            }
            k = k.saturating_add(1);
        }
        Ok(())
    }

    /// `k` から `to` まで、0 でない係数の訂正の 1 ビットを読みながら、0 の係数を `zeros` 個越えた次の 0 の係数へ進んだ位置。
    fn corrected(&mut self, mask: u64, mut k: u32, to: u32, mut zeros: u32) -> Result<u32, Stop> {
        while k <= to {
            if mask & bit(k) != 0 {
                self.take(1)?;
            } else if zeros == 0 {
                break;
            } else {
                zeros = zeros.saturating_sub(1);
            }
            k = k.saturating_add(1);
        }
        Ok(k)
    }

    /// ブロックの係数の下の桁を詰める走査。0 でない係数は 1 ビットずつ読む。
    fn refined(&mut self, mask: &mut u64, from: u32, to: u32) -> Result<(), Stop> {
        let mut k = from;
        while self.over == 0 && k <= to {
            let code = self.symbol()?;
            let run = u32::from(code >> 4);
            let size = u32::from(code & 15);
            if size != 0 {
                self.take(1)?;
            } else if run != 15 {
                let more = self.take(run)?;
                self.over = (1_u32 << run).saturating_add(more);
                break;
            }
            k = self.corrected(*mask, k, to, run)?;
            if size != 0 {
                *mask |= bit(k);
            }
            k = k.saturating_add(1);
        }
        if self.over > 0 {
            // 越える 0 の係数の数に限りが無いので、終わりまで訂正のビットを読む。
            self.corrected(*mask, k, to, u32::MAX)?;
            self.over = self.over.saturating_sub(1);
        }
        Ok(())
    }
}
