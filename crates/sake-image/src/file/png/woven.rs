//! 組み込んだ順 (Adam7) の PNG の画素。

use sake_num::{Absent, OrAbsent as _};

use super::super::{Fault, Rows};
use super::{Chunks, Runs, Taken, moved, place, row_len, step, unfiltered, unpacked};
use crate::Size;

/// 組み込んだ順の絵の、6 段目までを一度に解くバイト数の下限。
const BLOCK: usize = 2048;

/// Adam7 の、段ごとの左上の画素と、横と縦の間隔。
pub(super) const ADAM7: [(u32, u32, u32, u32); 7] = [(0, 0, 8, 8), (4, 0, 8, 8), (0, 4, 4, 8), (2, 0, 4, 4), (0, 2, 2, 4), (1, 0, 2, 2), (0, 1, 1, 2)];

/// 組み込んだ順 (Adam7) の一段。
#[derive(Clone, Copy, Debug)]
struct Pass {
    /// 流れの中の始まり。
    start: usize,
    /// 一行のバイト数 (頭の 1 バイトも)。
    line: usize,
    width: u32,
    height: usize,
    /// 左上の画素と、横と縦の間隔。
    grid: (u32, u32, u32, u32),
}

impl Pass {
    /// 絵の 0 行目に使うか。
    ///
    /// # 契約
    /// - 後: 上の端から始まって、行のある段なら真 @test(woven_pictures_keep_whole_passes)
    ///
    /// 篩型で絞らない: 段はどれでも
    const fn first(&self) -> bool {
        let (_, top, _, _) = self.grid;
        top == 0 && self.height > 0
    }

    /// 流れの中の終わり。
    ///
    /// # 契約
    /// - 後: 始まりに、行の数だけ一行のバイト数を足した所 @test(woven_pictures_keep_whole_passes)
    ///
    /// 篩型で絞らない: 段はどれでも
    const fn end(&self) -> usize {
        self.start.saturating_add(self.height.saturating_mul(self.line))
    }

    /// 絵の上から `rows` 行に使う段の行の終わりの、画素の流れの中の位置。使う行が無ければ 0。
    ///
    /// # 契約
    /// - 拒む: 番地の幅に収まらない行の数は `Pixels`
    /// - 後: `rows` 行目より上の、段の最後の行の終わり @test(a_partial_woven_stream_gives_the_rows_it_reaches)
    ///
    /// 篩型で絞らない: 行はどの値でも
    fn reach(&self, rows: u32) -> Result<usize, Fault> {
        let (_, top, _, down) = self.grid;
        let count = usize::try_from(rows.saturating_sub(top).div_ceil(down)).map_err(|_| Fault::Pixels)?.min(self.height);
        Ok(if count == 0 { 0 } else { self.start.saturating_add(count.saturating_mul(self.line)) })
    }

    /// 段の行 `lines` を絵に置く。
    ///
    /// # 契約
    /// - 拒む: 番地の幅に収まらなければ `Pixels`
    /// - 後: 段の画素だけが変わる @test(woven_pictures_keep_whole_passes)
    /// - 変える: rows
    /// - 失敗: 変えうる rows — そこまでの画素を置いた後で止まる
    ///
    /// 篩型で絞らない: 行はどのバイト列でも
    #[flux_rs::spec(fn(&Self, &[Vec<u8>], &mut Rows, u32) -> Result<(), Fault>)]
    fn lay(&self, lines: &[Vec<u8>], rows: &mut Rows, bits: u32) -> Result<(), Fault> {
        let (left, top, across, down) = self.grid;
        let across = usize::try_from(across).map_err(|_| Fault::Pixels)?;
        let down = usize::try_from(down).map_err(|_| Fault::Pixels)?;
        for (y, line) in (top..).step_by(down).zip(lines) {
            let mut row = rows.take(y);
            for (at, x) in (0..self.width).zip((left..).step_by(across)) {
                place(&mut row, x, line, at, bits)?;
            }
            rows.put(y, row);
        }
        Ok(())
    }
}

/// 大きさから、段の並びを決める。
///
/// # 契約
/// - 拒む: 番地の幅に収まらない絵は `Pixels`
/// - 後: 7 つの段。幅か高さの無い段は 0 行 @test(woven_pictures_keep_whole_passes)
///
/// 篩型で絞らない: 大きさはどの値でも (拒む)
fn passes(size: Size, bits: u32) -> Result<Vec<Pass>, Fault> {
    let mut passes = Vec::new();
    let mut start = 0_usize;
    for grid in ADAM7 {
        let (left, top, across, down) = grid;
        let width = size.width.saturating_sub(left).div_ceil(across);
        let height = if width == 0 { 0 } else { size.height.saturating_sub(top).div_ceil(down) };
        let height = usize::try_from(height).map_err(|_| Fault::Pixels)?;
        let line = row_len(width, bits)?.saturating_add(1);
        passes.push(Pass { start, line, width, height, grid });
        start = start.saturating_add(height.saturating_mul(line));
    }
    Ok(passes)
}

/// 流れの中の行の並び (段ごとの、頭の 1 バイトも入れた行のバイト数と行の数)。
///
/// # 契約
/// - 拒む: 番地の幅に収まらない絵は `Pixels`
/// - 後: 7 段の並び @test(woven_pictures_keep_whole_passes)
///
/// 篩型で絞らない: 大きさはどの値でも (拒む)
pub(super) fn lines(size: Size, bits: u32) -> Result<Vec<(usize, usize)>, Fault> {
    Ok(passes(size, bits)?.iter().map(|pass| (pass.line, pass.height)).collect())
}

/// 組み込んだ絵の上から `rows` 行を作るのに要る、画素の流れの中身の長さ。
///
/// Windows は上の行から順に作るので、それまでのどの行に使う段の行も揃う所まで要る。
///
/// # 契約
/// - 拒む: [`passes`] の拒むもの
/// - 後: 段ごとの、`rows` 行目より上の行の終わりのうち最も後。全ての行なら 7 段目の終わり @test(a_partial_woven_stream_gives_the_rows_it_reaches)
///
/// 篩型で絞らない: 大きさと行はどの値でも (拒む)
pub(super) fn length(size: Size, bits: u32, rows: u32) -> Result<usize, Fault> {
    let mut length = 0_usize;
    for pass in passes(size, bits)? {
        length = length.max(pass.reach(rows)?);
    }
    Ok(length)
}

/// 6 段目までを解く、一回ごとのバイト数。`end` は 6 段目の終わり。
///
/// Windows は絵の 0 行目を作りながら、使う段の初めの行が揃うまで [`BLOCK`] バイト以上ずつ解く。1 行目は 7 段目から来るので、残りを
/// 一度に解く。
///
/// # 契約
/// - 後: 足すと `end` になる @test(woven_pictures_keep_whole_passes)
///
/// 篩型で絞らない: 段の並びはどの値でも
fn turns(passes: &[Pass], end: usize) -> Runs {
    let mut turns = Vec::new();
    let mut held = 0_usize;
    for pass in passes.iter().filter(|pass| pass.first() && pass.start < end) {
        let missing = pass.start.saturating_add(pass.line).saturating_sub(held);
        if missing > 0 {
            let turn = missing.max(BLOCK).min(end.saturating_sub(held));
            held = held.saturating_add(turn);
            turns.push((turn, 1));
        }
    }
    turns.push((end.saturating_sub(held), 1));
    turns
}

/// 組み込んだ順 (Adam7) に並ぶ画素の行。
///
/// # 契約
/// - 拒む: 番地の幅に収まらない絵は `Pixels`
/// - 後: 6 段目までは [`turns`] の回ごとに揃った分だけ残り、終わりの揃わない行はフィルタを戻さない。0 行目を作る回の途中で流れが決まりどおりに終わっていれば、足りなかった段の初めの行も、フィルタを戻さずにあるだけ残る。7 段目は [`straight`] と同じ行が残る @test(woven_pictures_keep_whole_passes)
///
/// 篩型で絞らない: 大きさはどの値でも (拒む)
pub(super) fn woven(found: &Chunks<'_>, size: Size, bits: u32) -> Result<Rows, Fault> {
    let len = row_len(size.width, bits)?;
    let mut rows = Rows::new(vec![0; len]);
    let passes = passes(size, bits)?;
    let seventh = passes.last().copied().ok_or(Fault::Pixels)?;
    let mut runs = turns(&passes, seventh.start);
    runs.push((seventh.line, seventh.height));
    let (mut data, taken) = unpacked(found, &runs);
    let held = if let Taken::Bad(held) = taken { held } else { data.len() };
    let (moved, _) = moved(&runs, held);
    let short = taken == Taken::Short && held < seventh.start;
    let written = if found.partial {
        // 途中まで読んだ流れは、揃った行を全て残す (読み手は、使う行が揃うまでしか流れを読まない)。
        held
    } else if taken == Taken::Short && !short {
        // 7 段目の途中までの行の残りは 0。
        let part = held.saturating_sub(seventh.start).next_multiple_of(seventh.line);
        data.resize(seventh.start.saturating_add(part), 0);
        data.len()
    } else {
        moved
    };
    let late = if short { passes.iter().position(|pass| pass.first() && pass.start.saturating_add(pass.line) > written) } else { None };
    for (at, pass) in passes.iter().enumerate() {
        let kept = data.get(pass.start..pass.end().min(written)).absent(Absent::PastEnd, &[]);
        let step = step(bits)?;
        let len = pass.line.saturating_sub(1);
        let mut lines = unfiltered(kept, len, step);
        // 揃わなかった行。
        let part = if late == Some(at) {
            data.get(pass.start..held.min(pass.start.saturating_add(pass.line))).absent(Absent::PastEnd, &[])
        } else {
            kept.chunks_exact(pass.line).remainder()
        };
        if let Some((_, part)) = part.split_first() {
            let mut part = part.to_vec();
            part.resize(len, 0);
            lines.push(part);
        }
        pass.lay(&lines, &mut rows, bits)?;
    }
    Ok(rows)
}
