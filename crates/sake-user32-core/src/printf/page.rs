//! wsprintf の出力: 上限までの文字の並びと、整数と文字列の詰め方。

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::guest::Short;
use sake_winapi::step::Halt;

use super::{Digits, Shortfall, Spec, short_of, shortfall};
use super::render::broken;

/// 出力の文字の数の上限 (終わりの 0 を含めない)。
pub(super) const LIMIT: usize = 1024;

/// `count` が正なら その数、他は 0。
///
/// # 契約
/// - 後: 負なら 0、他は同じ値 @kani(printf_fill_and_refusal)
pub(super) fn positive(count: i32) -> usize {
    sake_num::host_len(count.max(0).unsigned_abs())
}

/// 整数に足す文字の数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Padding {
    /// 精度に合わせる 0。
    pub(super) zeros: usize,
    /// 幅に合わせる空白か 0。
    pub(super) fill: usize,
}

/// `digits` 桁の整数を、精度と幅に合わせて足す文字の数。`#` の `0x` は幅に数えない。
///
/// # 契約
/// - 後: 精度から桁の数を引いた数の 0 と、幅から桁・その 0・`-` を引いた数の詰める文字 (どちらも負なら 0。32 ビットで回り込む) @kani(printf_fill_and_refusal) @test(sake::guests printfint::the_default_host_matches_windows)
pub(super) fn padding(width: i32, precision: i32, digits: i32, negative: bool) -> Padding {
    let Shortfall { zeros, fill } = shortfall(Digits { width, precision, digits }, negative);
    Padding { zeros: positive(zeros), fill: positive(fill) }
}

/// 出力が途中で止まったときの、終わりの 0 の位置と返す数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Stop {
    /// 終わりの 0 を書く位置。
    pub(super) end: usize,
    /// 返す文字の数。
    pub(super) count: usize,
}

/// 書いている途中の出力。
#[derive(Debug, Default)]
pub(super) struct Page {
    /// 前から順に書いた文字の単位 (いつも [`LIMIT`] 以下)。
    pub(super) units: Short<u16>,
}

/// 書いた出力。
pub(super) struct Written {
    /// ゲストへ書く単位 (終わりの 0 と、数字の途中で止まったときの その後ろに残る数字を含む)。
    pub(super) units: Short<u16>,
    /// 返す文字の数。
    pub(super) count: usize,
}

impl Page {
    /// あと書ける文字の数。
    pub(super) fn room(&self) -> usize {
        LIMIT.saturating_sub(self.units.len())
    }

    /// 並び `units` を書く。
    ///
    /// # 契約
    /// - 拒む: 上限に収まらなければ、収まる分を書いて `Stop` (終わりの 0 も返す数も上限)
    /// - 後: 全てを書いた @test(sake::guests printfend::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 収まる分を書く
    #[flux_rs::spec(fn(&mut Self, &[u16]) -> Result<(), Stop>)]
    pub(super) fn put(&mut self, units: &[u16]) -> Result<(), Stop> {
        let room = self.room();
        if let Some((written, [_, ..])) = units.split_at_checked(room) {
            self.units.extend_from_slice(written);
            return Err(Stop { end: LIMIT, count: LIMIT });
        }
        self.units.extend_from_slice(units);
        Ok(())
    }

    /// 単位 `unit` を `count` 個書く。
    ///
    /// # 契約
    /// - 拒む: 上限に収まらなければ、収まる分を書いて `Stop` (終わりの 0 も返す数も上限)
    /// - 後: 全てを書いた @test(sake::guests printfend::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 収まる分を書く
    #[flux_rs::spec(fn(&mut Self, u16, usize) -> Result<(), Stop>)]
    pub(super) fn repeat(&mut self, unit: u16, count: usize) -> Result<(), Stop> {
        let room = self.room();
        self.units.extend(std::iter::repeat_n(unit, count.min(room)));
        if count > room { Err(Stop { end: LIMIT, count: LIMIT }) } else { Ok(()) }
    }

    /// 整数の数字 `digits` (下の桁から) を、`mark` (符号か `0x`、下の桁に続く順) と詰める文字を付けて書く。
    ///
    /// Windows は下の桁から書いて最後に裏返すので、途中で上限に当たると裏返す前の並びが残る。数字だけで残りを使い切ると、
    /// その数字の始めに終わりの 0 を書く (後ろの数字は残る)。
    ///
    /// # 契約
    /// - 拒む: 上限に当たれば `Stop` @test(sake::guests printfend::the_default_host_matches_windows)
    /// - 後: 詰めた整数を書いた @test(sake::guests printfint::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 上限までの、裏返す前の並び
    #[flux_rs::sig(fn(&mut Self, Spec, &[u16], &[u16], Padding) -> Result<(), Stop>)]
    pub(super) fn integer(&mut self, spec: Spec, digits: &[u16], mark: &[u16], padding: Padding) -> Result<(), Stop> {
        let start = self.units.len();
        if let Some(kept) = digits.get(..self.room()) {
            self.put(kept)?;
            return Err(Stop { end: start, count: LIMIT });
        }
        let Padding { zeros, fill } = padding;
        self.put(digits)?;
        self.repeat(u16::from(b'0'), zeros)?;
        if spec.zero && !spec.left {
            self.repeat(u16::from(b'0'), fill)?;
            self.put(mark)?;
        } else {
            self.put(mark)?;
            if !spec.left {
                self.repeat(u16::from(b' '), fill)?;
            }
        }
        if let Some(written) = self.units.get_mut(start..) {
            written.reverse();
        }
        if spec.left { self.repeat(u16::from(b' '), fill) } else { Ok(()) }
    }

    /// 文字の並び `text` を幅に合わせて書く。`converted` は文字種を変えた並び。
    ///
    /// 文字種を変えるときは、詰めた長さが残りより短くなければ何も書かずにそこで終わり、返す数もそこまでの数になる。
    ///
    /// # 契約
    /// - 拒む: 上限に当たるか、変えた並びが収まらなければ `Stop` @test(sake::guests printfset::the_default_host_matches_windows)
    /// - 後: 詰めた並びを書いた。詰める文字は `0` の印があれば左寄せでも 0 @test(sake::guests printfend::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 収まる分を書く
    #[flux_rs::sig(fn(&mut Self, Spec, &[u16], bool) -> Result<Result<(), Stop>, Halt>)]
    pub(super) fn text(&mut self, spec: Spec, text: &[u16], converted: bool) -> Result<Result<(), Stop>, Halt> {
        let length = i32::try_from(text.len()).map_err(|_| broken("文字の並びの長さ"))?;
        let fill = positive(short_of(spec, length));
        let start = self.units.len();
        if converted && text.len().saturating_add(fill) >= self.room() {
            return Ok(Err(Stop { end: start, count: start }));
        }
        let filler = u16::from(if spec.zero { b'0' } else { b' ' });
        Ok(if spec.left {
            self.put(text).and_then(|()| self.repeat(filler, fill))
        } else {
            self.repeat(filler, fill).and_then(|()| self.put(text))
        })
    }

    /// 書き終わった出力。`stopped` は途中で止まった所。
    ///
    /// # 契約
    /// - 後: 終わりの 0 を置いた単位と、返す文字の数 @test(sake::guests printfend::the_default_host_matches_windows)
    pub(super) fn finish(self, stopped: Option<Stop>) -> Written {
        let mut units = self.units;
        let Stop { end, count } = stopped.absent(Absent::Unset, Stop { end: units.len(), count: units.len() });
        match units.get_mut(end) {
            Some(unit) => *unit = 0,
            None => units.push(0),
        }
        Written { units, count }
    }
}
