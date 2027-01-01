//! TabbedTextOutA のタブの位置と描く順の計算。
//!
//! Windows 実機 (guest/tabtext.golden) で測った規則:
//! - タブ位置は原点からの画素。今の終わりより右のものを先頭から順に使い、過ぎたものは捨てる。負の値はその位置で終わる右寄せで、
//!   右寄せの区切りは、今の終わりより右から始まるときだけ使う (ちょうど今の終わりから始まるのは捨てる)。
//! - 位置の数が 1 なら、その値の間隔の倍数を繰り返し使う (負なら右寄せ)。位置が無いか使い切ったら、平均の文字の幅 (ダイアログの
//!   基準の単位の幅) の 8 倍の間隔を使う。倍数は (今の終わり - 原点) を間隔で割って 0 の方へ丸めた数に 1 を足した倍。
//! - 区切りごとに、前の終わりから区切りの終わりまでを背景の色で塗ってから文字を書く (OPAQUE のときだけ塗る)。
//! - 区切りごとの描き方は ETO_OPAQUE の ExtTextOut と同じ。TA_UPDATECP の DC では文字は現在の位置から詰めて書き、塗る所と
//!   答えは引数の位置から。TA_RIGHT と TA_CENTER は無いものとして扱う。
//! - 答えは上の語が tmHeight、下の語が引数の x から終わりまでの幅。長さ 0 は 0 を返して最後のエラーを変えず、描けば 0 にする。

pub mod calls;
#[cfg(test)]
mod tests;

/// タブの位置の指定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stops<'a> {
    /// 原点からの位置の並び。
    pub at: &'a [i32],
    /// 原点。
    pub origin: i32,
    /// 既定の間隔。
    pub every: i32,
}

/// 区切りの置き場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    /// 文字を書き始める位置。
    pub start: i32,
    /// 区切りの終わり。
    pub end: i32,
}

/// 置けない指定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// 32 ビットに収まらないか、間隔が 0。
    Unmeasured,
}

/// 52 の英字の幅の和 `letters` の、平均の文字の幅 (ダイアログの基準の単位の幅): 26 で割って 1 を足し 2 で割った数。
///
/// # 契約
/// - 拒む: 負の和は `None` @test(the_average_rounds_half_of_the_alphabet)
/// - 後: (和 / 26 + 1) / 2 @test(the_average_rounds_half_of_the_alphabet) @test(sake::guests tabtext::the_default_host_matches_windows)
#[must_use]
pub fn average(letters: i32) -> Option<i32> {
    u32::try_from(letters).ok().and_then(|sum| i32::try_from((sum / 26).checked_add(1)? / 2).ok())
}

/// バイト `bytes` をタブ (0x09) で区切る。
///
/// # 契約
/// - 後: 区切りの数はタブの数 + 1 で、タブを挟んで繋ぐと元に戻る @test(joining_the_segments_restores_the_text)
#[must_use]
pub fn split(bytes: Vec<u8>) -> Vec<Vec<u8>> {
    let mut done = Vec::new();
    let mut last = Vec::new();
    for byte in bytes {
        if byte == 0x09 {
            done.push(core::mem::take(&mut last));
        } else {
            last.push(byte);
        }
    }
    done.push(last);
    done
}

/// 文字の幅 `widths` の和。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ `None` @test(the_total_is_the_sum_of_the_widths)
/// - 後: 和 @test(the_total_is_the_sum_of_the_widths)
#[must_use]
pub fn total(widths: &[i32]) -> Option<i32> {
    widths.iter().try_fold(0_i32, |sum, width| sum.checked_add(*width))
}

/// 原点から `step` ごとの位置のうち、`current` の次のもの (割り算は 0 の方へ丸めるので、原点より左の `current` の次は原点より
/// 左にもなる)。
fn multiple(origin: i32, step: i32, current: i32) -> Option<i32> {
    current.checked_sub(origin)?.checked_div(step)?.checked_add(1)?.checked_mul(step)?.checked_add(origin)
}

/// 次のタブの後の、幅 `width` の区切りの置き場所。`left` は使っていないタブの位置で、使ったものと過ぎたものを除く。
fn next(stops: Stops<'_>, left: &mut &[i32], current: i32, width: i32) -> Option<Place> {
    if let &[every] = stops.at {
        let step = every.checked_abs()?;
        let mut end = multiple(stops.origin, step, current)?;
        if every >= 0 {
            return Some(Place { start: end, end: end.checked_add(width)? });
        }
        // 右寄せの繰り返しは、区切りが今の終わりより右から始まる最初の倍数。
        if end.checked_sub(width)? <= current {
            let short = current.checked_add(width)?.checked_sub(end)?.checked_add(1)?;
            let more = short.checked_add(step)?.checked_sub(1)?.checked_div(step)?.checked_mul(step)?;
            end = end.checked_add(more)?;
        }
        return Some(Place { start: end.checked_sub(width)?, end });
    }
    while let Some((&stop, rest)) = left.split_first() {
        *left = rest;
        let at = stops.origin.checked_add(stop.checked_abs()?)?;
        if at <= current {
            continue;
        }
        if stop >= 0 {
            return Some(Place { start: at, end: at.checked_add(width)? });
        }
        let start = at.checked_sub(width)?;
        if start > current {
            return Some(Place { start, end: at });
        }
    }
    let start = multiple(stops.origin, stops.every, current)?;
    Some(Place { start, end: start.checked_add(width)? })
}

/// 幅 `widths` の区切り (タブで分けた順) を、`x` から置く。
///
/// # Errors
/// 32 ビットに収まらないか、間隔が 0。
///
/// # 契約
/// - 後: 最初の区切りは `x` から、後の区切りは前の終わりより右 @test(the_segments_never_overlap) @test(sake::guests tabtext::the_default_host_matches_windows)
pub fn placed(widths: &[i32], stops: Stops<'_>, x: i32) -> Result<Vec<Place>, Refusal> {
    let mut places: Vec<Place> = Vec::with_capacity(widths.len());
    let mut left = stops.at;
    for &width in widths {
        let place = match places.last() {
            None => x.checked_add(width).map(|end| Place { start: x, end }),
            Some(before) => next(stops, &mut left, before.end, width),
        };
        places.push(place.ok_or(Refusal::Unmeasured)?);
    }
    Ok(places)
}
