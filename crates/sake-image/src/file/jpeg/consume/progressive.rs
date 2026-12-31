//! 段階のある JPEG を上の行から解読するとき、ファイルのどこまで要るか。
//!
//! Windows の読み手は一度ファイルを終わりまで読み、先頭へ戻って、要る行まで読み足す。行が解読できるのは、前の走査が全部と、最後の
//! 走査がその MCU の行まで届いたとき (docs/measured/windowscodecs.md の「ゲストの作った流れの JPEG」)。最後の走査の MCU の行ごとの
//! 終わりの位置は、libjpeg のビットの読み方で求める。交流の係数を詰める走査の読むビット数は、前の走査で 0 でなくなった係数で
//! 決まるので、ブロックごとにその印を持つ。

use sake_save::Save;

use sake_num::{Absent, OrAbsent};

use super::{Bits, Head, Shrink, Stop, Table, framed, marked, segment, span, tabled};
use crate::file::jpeg::consume::Reached;

#[cfg(test)]
mod tests;

/// 走査の一つ。
struct Scan {
    /// 符号の始まり。
    start: u64,
    /// 部品の番号と交流の表の番号。
    parts: Vec<(u8, usize)>,
    /// 係数の始まりと終わり。
    band: (u8, u8),
    /// 前の走査の下の桁を詰めるか。
    refines: bool,
    /// この走査の交流の表。
    runs: [Table; 4],
}

/// ファイルの全体。
struct Whole {
    head: Head,
    /// 部品の番号と細かさ。
    parts: Vec<(u8, u8)>,
    scans: Vec<Scan>,
}

/// JPEG の読み方。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Planned {
    /// 段階の無い絵か、他の作り。上から順に [`super::Consumed`] で解読する。
    Sequential,
    /// 段階のある絵で、終わりの印がまだ届いていない。
    More,
    /// 読む順を測っていない段階のある絵。
    Unmeasured,
    /// 段階のある絵の、行ごとに要る所。
    Progressive(Plan),
}

/// 段階のある絵の、行ごとに要る所。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Plan {
    /// 最後の走査の MCU の行ごとの、解読に要るファイルの先頭からのバイト数。
    ends: Vec<u64>,
    /// 絵の高さ。
    height: u32,
    /// MCU の縦の画素の数。
    side: u32,
    /// 色の縦が半分で、前後の行を見る。
    context: bool,
}

impl Plan {
    /// 先頭から `have` バイトで解読できる MCU の行の数。
    fn done(&self, have: usize) -> u32 {
        counted(self.ends.iter().take_while(|&&end| usize::try_from(end).is_ok_and(|end| end <= have)).count())
    }

    /// 元の大きさで解読するとき、先頭から `have` バイトで上から `rows` 行が解読できるか。縮めた解読は測っていない。
    ///
    /// # 契約
    /// - 後: 届けば `Ready`、足りなければ `More`、縮めた解読は `Unmeasured` @test(sake_image::file::jpeg::consume::progressive::tests::rows_need_the_last_scan_down_to_them)
    #[must_use]
    pub fn advance(&self, have: usize, rows: u32, shrink: Shrink) -> Reached {
        if shrink != Shrink::Whole {
            return Reached::Unmeasured;
        }
        let rows = rows.min(self.height);
        let units = counted(self.ends.len());
        let wanted = if rows == 0 {
            0
        } else if self.context {
            (rows.saturating_add(1) / 16).saturating_add(1).min(units)
        } else {
            rows.div_ceil(self.side)
        };
        if self.done(have) >= wanted { Reached::Ready } else { Reached::More }
    }

    /// 先頭から `have` バイトで解読できる、上からの行の数。
    ///
    /// # 契約
    /// - 後: 前後の行を見る絵は、次の MCU の行が無い下の 2 行を数えない @test(sake_image::file::jpeg::consume::progressive::tests::rows_need_the_last_scan_down_to_them)
    #[must_use]
    pub fn ready(&self, have: usize) -> u32 {
        let done = self.done(have);
        if done >= counted(self.ends.len()) {
            self.height
        } else if self.context {
            done.saturating_mul(self.side).saturating_sub(2)
        } else {
            done.saturating_mul(self.side)
        }
    }

    /// ファイルの先頭 `data` の JPEG の読み方。
    ///
    /// # 契約
    /// - 拒む: 最後の走査が輝度の交流でない絵、再開の印のある段階のある絵、測っていない細かさは `Unmeasured` @test(sake_image::file::jpeg::consume::progressive::tests::sequential_and_cut_files_are_told_apart)
    /// - 後: 段階のある絵は終わりの印まで届けば行ごとの位置 @test(sake_image::file::jpeg::consume::progressive::tests::sequential_and_cut_files_are_told_apart) @test(sake_image::file::jpeg::consume::progressive::tests::rows_need_the_last_scan_down_to_them)
    #[must_use]
    pub fn of(data: &[u8]) -> Planned {
        match whole(data) {
            Ok(None) => Planned::Sequential,
            Ok(Some(whole)) => match planned(data, &whole) {
                Ok(plan) => Planned::Progressive(plan),
                Err(Stop::More | Stop::Cut | Stop::Unmeasured) => Planned::Unmeasured,
            },
            Err(Stop::More) => Planned::More,
            Err(Stop::Unmeasured | Stop::Cut) => Planned::Unmeasured,
        }
    }
}

/// 数 `count`。u32 に入らない数は上限。
fn counted(count: usize) -> u32 {
    match u32::try_from(count) {
        Ok(count) => count,
        Err(core::num::TryFromIntError { .. }) => u32::MAX,
    }
}

/// 終わりの印までの走査を集める。段階の無い絵は `None`。
fn whole(data: &[u8]) -> Result<Option<Whole>, Stop> {
    let (mut head, mut parts, mut scans) = (Head::default(), Vec::new(), Vec::new());
    let (mut progressive, mut restarts) = (false, false);
    let mut at = 2_usize;
    loop {
        let marker = marked(data, at)?;
        if marker == 0xd9 {
            // 再開の印のある段階のある絵は測っていない。
            if progressive && restarts {
                return Err(Stop::Unmeasured);
            }
            return Ok(progressive.then_some(Whole { head, parts, scans }));
        }
        let (body, next) = segment(data, at)?;
        at = next;
        match marker {
            0xc2 => {
                parts = framed(&mut head, body)?;
                progressive = true;
            }
            0xc4 => tabled(&mut head, body)?,
            0xdd => restarts = body != [0, 0],
            0xda => {
                scans.push(scan(&head, body, at)?);
                at = skipped(data, at)?;
            }
            0xdb | 0xe0..=0xef | 0xfe => {}
            // 段階の無い絵の見出し (C0・C1) と他の区切りの絵は、ここでは読まない。
            _ => return Ok(None),
        }
    }
}

/// 走査の見出し `body` の走査。`start` は符号の始まり。
fn scan(head: &Head, body: &[u8], start: usize) -> Result<Scan, Stop> {
    let (&count, rest) = body.split_first().ok_or(Stop::Unmeasured)?;
    let chosen = rest.as_chunks::<2>().0;
    let count = usize::from(count);
    let parts: Vec<(u8, usize)> = chosen.iter().take(count).map(|&[id, tables]| (id, usize::from(tables & 15))).collect();
    let after = count.checked_mul(2).and_then(|used| rest.get(used..)).ok_or(Stop::Unmeasured)?;
    let &[from, to, approximation] = after else { return Err(Stop::Unmeasured) };
    let start = u64::try_from(start).map_err(|_| Stop::Unmeasured)?;
    Ok(Scan { start, parts, band: (from, to), refines: approximation >> 4 != 0, runs: head.runs.clone() })
}

/// `from` からの符号の次の印の位置。
fn skipped(data: &[u8], from: usize) -> Result<usize, Stop> {
    let mut at = from;
    loop {
        let &[first, second] = span(data, at, 2)? else { return Err(Stop::More) };
        if first == 0xff && !matches!(second, 0 | 0xd0..=0xd7 | 0xff) {
            return Ok(at);
        }
        at = at.saturating_add(1);
    }
}

/// 最後の走査の MCU の行ごとの終わりの位置を求める。
fn planned(data: &[u8], whole: &Whole) -> Result<Plan, Stop> {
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
    let mut ends = Vec::new();
    for scan in whole.scans.iter().filter(|scan| alone(scan)) {
        let &[(_, table)] = scan.parts.as_slice() else { return Err(Stop::Unmeasured) };
        let table = scan.runs.get(table).ok_or(Stop::Unmeasured)?;
        let mut bits = Bits { at: scan.start, ..Bits::default() };
        let mut over = 0_u32;
        for (line, number) in marks.chunks_mut(row.max(1)).zip(1_u32..) {
            for mask in line {
                if scan.refines {
                    refined(data, &mut bits, table, scan.band, (mask, &mut over))?;
                } else {
                    first(data, &mut bits, table, scan.band, (mask, &mut over))?;
                }
            }
            if core::ptr::eq(scan, last) && (number.is_multiple_of(down) || number == high) {
                ends.push(bits.at);
            }
        }
    }
    Ok(Plan { ends, height: whole.head.height, side: down.saturating_mul(8), context: down == 2 })
}

/// 係数 `k` の印。
fn bit(k: u32) -> u64 {
    1_u64.checked_shl(k).absent(Absent::PastEnd, 0)
}

/// ブロックの帯 `band` を初めて読む走査。`over` は残りの、係数の無いブロックの数。
fn first(data: &[u8], bits: &mut Bits, table: &Table, (from, to): (u8, u8), (mask, over): (&mut u64, &mut u32)) -> Result<(), Stop> {
    if *over > 0 {
        *over = over.saturating_sub(1);
        return Ok(());
    }
    let mut k = u32::from(from);
    while k <= u32::from(to) {
        let code = bits.symbol(data, true, table)?;
        let (run, size) = (u32::from(code >> 4), u32::from(code & 15));
        if size != 0 {
            k = k.saturating_add(run);
            bits.take(data, true, size)?;
            *mask |= bit(k);
        } else if run == 15 {
            k = k.saturating_add(15);
        } else {
            let more = bits.take(data, true, run)?;
            *over = (1_u32 << run).saturating_add(more).saturating_sub(1);
            break;
        }
        k = k.saturating_add(1);
    }
    Ok(())
}

/// ブロックの帯 `band` の下の桁を詰める走査。0 でない係数は 1 ビットずつ読む。
fn refined(data: &[u8], bits: &mut Bits, table: &Table, (from, to): (u8, u8), (mask, over): (&mut u64, &mut u32)) -> Result<(), Stop> {
    let to = u32::from(to);
    let mut k = u32::from(from);
    if *over == 0 {
        while k <= to {
            let code = bits.symbol(data, true, table)?;
            let (mut run, size) = (u32::from(code >> 4), code & 15);
            if size != 0 {
                bits.take(data, true, 1)?;
            } else if run != 15 {
                let more = bits.take(data, true, run)?;
                *over = (1_u32 << run).saturating_add(more);
                break;
            }
            while k <= to {
                if *mask & bit(k) != 0 {
                    bits.take(data, true, 1)?;
                } else if run == 0 {
                    break;
                } else {
                    run = run.saturating_sub(1);
                }
                k = k.saturating_add(1);
            }
            if size != 0 {
                *mask |= bit(k);
            }
            k = k.saturating_add(1);
        }
    }
    if *over > 0 {
        while k <= to {
            if *mask & bit(k) != 0 {
                bits.take(data, true, 1)?;
            }
            k = k.saturating_add(1);
        }
        *over = over.saturating_sub(1);
    }
    Ok(())
}
