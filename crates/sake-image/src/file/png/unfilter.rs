//! 圧縮をほどいて行のフィルタを外す。

use super::*;

/// 解いた流れから行を移し終えた所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Taken {
    /// 絵の行が全て揃った。
    All,
    /// 流れは決まりどおりに終わったが、絵には足りない。
    Short,
    /// 途中でデータが無くなった。
    Cut,
    /// 誤りの前に、ここまでの行を移した。
    Bad(usize),
}

/// `at` までに移せる所と、その次に移すバイト数。
///
/// # 契約
/// - 後: `at` 以下で最も後の区切り。並びの終わりなら、次は 0 @test(errors_past_a_row_lose_it_within_a_portion)
pub(super) fn moved(runs: &Runs, at: usize) -> (usize, usize) {
    let mut start = 0_usize;
    for &(line, count) in runs {
        let end = start.saturating_add(line.saturating_mul(count));
        if at < end {
            let inside = at.saturating_sub(start);
            return (at.saturating_sub(inside.checked_rem(line).absent(Absent::DividedByZero, 0)), line);
        }
        start = end;
    }
    (start, 0)
}

/// 流れを解いて、行をどこまで移せるかを決める。
///
/// 次に移すバイト数より [`SPARE`] だけ多く解く。それだけ解けるか、読んだデータが尽きるごとに、揃った分を移す。
///
/// # 契約
/// - 後: 誤りがあれば、それを見つけた回より前に移した行だけ。絵が揃った後の誤りは見つけない @test(errors_past_a_row_lose_it_within_a_portion)
pub(super) fn unpacked(found: &Chunks<'_>, runs: &Runs) -> (Vec<u8>, Taken) {
    let (whole, _) = moved(runs, usize::MAX);
    let room = runs.iter().map(|&(line, _)| line).max().absent(Absent::Empty, 0).saturating_add(SPARE);
    let Flow { data, seams, end } = inflate(&found.pixels, &found.seams, whole.saturating_add(room).saturating_add(1));
    let taken = match end {
        End::Whole | End::Cut | End::More if data.len() >= whole => Taken::All,
        End::Whole | End::More => Taken::Short,
        End::Cut => Taken::Cut,
        End::Bad(_) => {
            let (mut taken, mut next) = moved(runs, 0);
            for (&held, last) in seams.iter().map(|held| (held, false)).chain(std::iter::once((&data.len(), true))) {
                while next > 0 && held > taken.saturating_add(next).saturating_add(SPARE) {
                    (taken, next) = moved(runs, taken.saturating_add(next).saturating_add(SPARE));
                }
                if !last && held > taken {
                    (taken, next) = moved(runs, held);
                }
            }
            if taken >= whole { Taken::All } else { Taken::Bad(taken) }
        }
    };
    (data, taken)
}

/// 上の行から順に並ぶ画素の行。
///
/// # 契約
/// - 拒む: 番地の幅に収まらない絵は `Pixels`
/// - 後: 流れが決まりどおりに終われば、途中までの行の残りは 0。ほかは、丸ごと移した行だけ @test(errors_past_a_row_lose_it_within_a_portion) @test(pictures_match_the_measured_files)
pub(super) fn straight(found: &Chunks<'_>, size: Size, bits: u32) -> Result<Rows, Fault> {
    let len = row_len(size.width, bits)?;
    let line = len.saturating_add(1);
    let height = usize::try_from(size.height).map_err(|_| Fault::Pixels)?;
    let (mut data, taken) = unpacked(found, &vec![(line, height)]);
    match taken {
        Taken::All => data.truncate(line.saturating_mul(height)),
        Taken::Short => data.resize(data.len().next_multiple_of(line), 0),
        Taken::Cut => {}
        Taken::Bad(held) => data.truncate(held),
    }
    let mut rows = Rows::new(vec![0; len]);
    let step = step(bits)?;
    for (y, row) in (0..).zip(unfiltered(&data, len, step)) {
        rows.put(y, row);
    }
    Ok(rows)
}

/// 左の画素までのバイト数。
///
/// # 契約
/// - 拒む: なし (番地の幅に収まる)
/// - 後: 1 画素のバイト数。1 バイトに満たなければ 1 @test(pictures_match_the_measured_files)
pub(super) fn step(bits: u32) -> Result<usize, Fault> {
    usize::try_from(bits.div_ceil(8)).map_err(|_| Fault::Pixels)
}

/// 丸ごとある行の、フィルタを戻した画素。
///
/// # 契約
/// - 後: 行の頭の種類 0 から 4 の決まりで戻した行。ほかの種類は 0 とみなす @test(filters_are_undone)
pub(super) fn unfiltered(data: &[u8], len: usize, step: usize) -> Vec<Vec<u8>> {
    let mut rows: Vec<Vec<u8>> = Vec::new();
    let mut above = vec![0; len];
    for line in data.chunks_exact(len.saturating_add(1)) {
        let Some((&kind, line)) = line.split_first() else { continue };
        let mut row: Vec<u8> = Vec::with_capacity(len);
        for (at, (&byte, &up)) in line.iter().zip(&above).enumerate() {
            let before = at.checked_sub(step);
            let left = before.and_then(|at| row.get(at)).copied().absent(Absent::PastEnd, 0);
            let base = match kind {
                1 => left,
                2 => up,
                3 => left.midpoint(up),
                4 => nearest(left, up, before.and_then(|at| above.get(at)).copied().absent(Absent::PastEnd, 0)),
                _ => 0,
            };
            row.push(byte.wrapping_add(base));
        }
        above.clone_from(&row);
        rows.push(row);
    }
    rows
}

/// 左・上・左上から見込んだ値に最も近いもの (Paeth のフィルタ)。
///
/// # 契約
/// - 後: 左 + 上 - 左上 に最も近い値。同じ近さなら左、上、左上の順 @kani(the_nearest_neighbor_is_chosen)
pub(crate) const fn nearest(left: u8, up: u8, corner: u8) -> u8 {
    let (by_left, by_up) = (up.abs_diff(corner), left.abs_diff(corner));
    // 左上が二つの間にあるときだけ、左上の遠さは二つの差になる。ほかでは和で、選ばれない。
    let between = (left >= corner) != (up >= corner);
    let by_corner = if between { by_left.abs_diff(by_up) } else { u8::MAX };
    if by_left <= by_up && by_left <= by_corner {
        left
    } else if by_up <= by_corner {
        up
    } else {
        corner
    }
}

/// 詰めた行 `from` の `at` 番目の画素を、行 `to` の `x` 番目に置く。
///
/// # 契約
/// - 拒む: 番地の幅に収まらなければ `Pixels`
/// - 後: `to` の `x` 番目は `from` の `at` 番目。ほかの画素は前のまま @kani(placed_pixels_leave_the_rest)
#[flux_rs::spec(fn(&mut [u8], u32, &[u8], u32, u32) -> Result<(), Fault>)]
pub(crate) fn place(to: &mut [u8], x: u32, from: &[u8], at: u32, bits: u32) -> Result<(), Fault> {
    let byte = |pixel: u32| usize::try_from(u64::from(pixel).wrapping_mul(u64::from(bits)) >> 3).map_err(|_| Fault::Pixels);
    let (target, source) = (byte(x)?, byte(at)?);
    if bits >= 8 {
        for (to, from) in to.iter_mut().skip(target).zip(from.iter().skip(source)).take(step(bits)?) {
            *to = *from;
        }
    } else if let (Some(to), Some(from)) = (to.get_mut(target), from.get(source)) {
        let shift = |pixel: u32| 8_u32.wrapping_sub(bits).wrapping_sub(pixel.wrapping_mul(bits) & 7);
        let mask = 0xff_u8.wrapping_shr(8_u32.wrapping_sub(bits));
        let value = from.wrapping_shr(shift(at)) & mask;
        *to = (*to & !mask.wrapping_shl(shift(x))) | value.wrapping_shl(shift(x));
    }
    Ok(())
}
