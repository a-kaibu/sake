//! 進み具合の棒 (msctls_progress32) の状態の動き方と、光の濃さ。規則は Windows 実機 (guest/wizprog.ja-golden・wizrange.ja-golden) で測った。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_gdi32_core::LIGHT_SPAN;
use sake_num::{Absent, OrAbsent};
use sake_save::Save;

/// 動かすタイマーの番号と周期 (ミリ秒)。
pub const MOVE: (u32, u32) = (2, 33);
/// 光の休みのタイマーの番号と周期 (ミリ秒)。
pub const REST: (u32, u32) = (3, 1000);
/// 伸びるのにかかる時間 (ミリ秒)。
const SPAN: u32 = 500;
/// 前に描いてからこの時間 (ミリ秒) を過ぎていれば、伸びている棒を動かすタイマーがその場で描く。実機の GetTickCount は約 15.6 ms ごとに進み、
/// 141 ms では求めるだけ、156 ms ではその場で描いた。
const STALE: u32 = 150;
/// 光が一度に進む幅。
const STRIDE: i32 = 12;

/// 範囲の下と上。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// 下。
    pub low: i32,
    /// 上。
    pub high: i32,
}

impl Limits {
    /// 範囲に収めた位置 (逆さの範囲は `low` 側を優先する)。
    ///
    /// # 契約
    /// - 後: `low` 以上 `high` 以下に収めた `pos` (`high` < `low` なら `low`) @kani(user_progress_clamp_in_range)
    ///
    /// 篩型で絞らない: 位置はどの値でも (収めるだけ)
    #[must_use]
    pub const fn clamp(self, pos: i32) -> i32 {
        let Limits { low, high } = self;
        if pos > high {
            if high < low { low } else { high }
        } else if pos < low {
            low
        } else {
            pos
        }
    }
}

/// 塗りの割合: `span` のうちの `gone`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Portion {
    /// 下端からの距離。
    pub gone: i32,
    /// 範囲の幅。
    pub span: i32,
}

/// 流れる光の左の端と、塗りの右の端。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flow {
    /// 光の左の端。
    pub light: i32,
    /// 塗りの右の端。
    pub right: i32,
}

/// 位置と見せている位置と伸び始めは範囲の中で、見せている位置と伸び始めは位置を超えない (棒の不変条件。性質の試験と証明が確かめる)。
#[cfg(any(test, kani))]
fn inside(bar: Bar) -> bool {
    (bar.low..=bar.high).contains(&bar.pos) && (bar.low..=bar.pos).contains(&bar.shown) && bar.growth.is_none_or(|(from, _)| (bar.low..=bar.pos).contains(&from))
}

/// 流れる光の、左の端と右の端。
///
/// # 契約
/// - 後: `light` から [`LIGHT_SPAN`] の幅 @test(the_light_is_as_wide_as_its_span)
///
/// 篩型で絞らない: 位置はどの値でも (飽和)
#[must_use]
pub fn light_ends(light: i32) -> (i64, i64) {
    let left = i64::from(light);
    (left, left.saturating_add(i64::from(LIGHT_SPAN)))
}

/// 進み具合の棒の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Bar {
    /// 範囲の下。
    #[save(1)]
    pub low: i32,
    /// 範囲の上。
    #[save(2)]
    pub high: i32,
    /// 位置。
    #[save(3)]
    pub pos: i32,
    /// 今見せている位置。
    #[save(4)]
    pub shown: i32,
    /// 伸びているなら、伸び始めの位置と GetTickCount の値。
    #[save(5)]
    pub growth: Option<(i32, u32)>,
    /// 流れている光の左の端 (前に描いたところ)。
    #[save(6)]
    pub light: Option<i32>,
    /// 動かすタイマーがあるか。
    #[save(7)]
    pub moving: bool,
    /// 光の休みのタイマーがあるか。
    #[save(8)]
    pub resting: bool,
    /// 前に描いたときの GetTickCount の値 (描いたことがなければ `None`)。
    #[save(9)]
    pub painted: Option<u32>,
    /// WM_SETFONT のフォント。
    #[save(10)]
    pub font: u32,
}

/// 状態が替わった後の描き直し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Redraw {
    /// 描き直さない。
    Keep,
    /// 全体を、消去も求めて、後で描き直させる。
    Later,
    /// 全体をその場で描き直す。
    Now,
}


impl Bar {
    /// 作ったばかりの棒。
    pub const NEW: Bar = Bar { low: 0, high: 100, pos: 0, shown: 0, growth: None, light: None, moving: false, resting: false, painted: None, font: 0 };

    /// 位置を `pos` にした (時計は `now`)。
    ///
    /// # 契約
    /// - 後: 範囲に収めた位置を覚える。増えれば今の時刻の位置 (伸びていなければ見せている位置) から伸び始め (伸びの途中なら描き直しを求め)、減れば見せる位置も替わる。替わるなら動かすタイマーを要り、光が流れておらずいっぱいでないなら休みのタイマーも要る。光が流れていれば後で、同じか減ればその場で描き直し、他は描き直さない @kani(user_bar_positions) @test(sake::wizard wizprog_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 位置と時刻はどの値でも (範囲に収める)
    #[must_use]
    #[flux_rs::spec(fn(Self, i32, u32) -> (Bar, Redraw))]
    pub fn moved(self, pos: i32, now: u32) -> (Bar, Redraw) {
        let pos = self.limits().clamp(pos);
        if pos == self.pos {
            return (self, Redraw::Now);
        }
        let resting = self.resting || self.light.is_none() && pos != self.high;
        let grows = pos > self.pos;
        let redraw = match (self.light, grows, self.growth) {
            (Some(_), ..) | (None, true, Some(_)) => Redraw::Later,
            (None, true, None) => Redraw::Keep,
            (None, false, _) => Redraw::Now,
        };
        // 伸びの途中なら、前に描いた位置ではなく、今の時刻の位置から伸び直す。
        let from = match self.growth {
            Some((from, begun)) => grown(from, self.pos, now.wrapping_sub(begun)).absent(Absent::Declined, self.pos),
            None => self.shown,
        };
        let (shown, growth) = if grows { (from, Some((from, now))) } else { (pos, None) };
        (Bar { pos, shown, growth, moving: self.moving || grows, resting, ..self }, redraw)
    }

    /// 範囲を `limits` にした (`visible` なら見えている)。
    ///
    /// # 契約
    /// - 拒む: 空の範囲、位置より上から始まる範囲 (Windows は位置を伸ばす)、伸びているか光っている棒、見えていて範囲が同じ棒は `None`
    /// - 後: 位置と見せている位置を新しい範囲に収め、その場で描き直す。他は変えない @kani(user_bar_new_ranges) @test(sake::wizard wizrange_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 範囲はどの値でも (空かを見て収めるだけ)
    #[must_use]
    #[flux_rs::spec(fn(Self, Limits, bool) -> Option<(Bar, Redraw)>)]
    pub const fn ranged(self, limits: Limits, visible: bool) -> Option<(Bar, Redraw)> {
        let Limits { low, high } = limits;
        if low >= high || self.pos < low || self.shown < low || self.growth.is_some() || self.light.is_some() || visible && low == self.low && high == self.high {
            return None;
        }
        Some((Bar { low, high, pos: limits.clamp(self.pos), shown: limits.clamp(self.shown), ..self }, Redraw::Now))
    }

    /// 動かすタイマーが届いた (時計は `now`)。
    ///
    /// # 契約
    /// - 後: 伸びている間は [`grown`] の位置を、伸び終われば位置を見せて、描いたことがあって前に描いてから [`STALE`] を過ぎていればその場で、他は後で描き直す。伸びていなければ、光が流れているときだけ後で描き直す。どちらも終わっていればタイマーは要らず、いっぱいになれば休みのタイマーも要らない @kani(user_bar_ticks) @test(sake::wizard wizprog_matches_japanese_windows) @test(sake::wizard wizbeat_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 時刻はどの値でも (引いて比べるだけ)
    #[must_use]
    #[flux_rs::spec(fn(Self, u32) -> (Bar, Redraw))]
    pub fn ticked(self, now: u32) -> (Bar, Redraw) {
        let lit = self.light.is_some();
        let Some((from, begun)) = self.growth else {
            return (Bar { moving: lit, ..self }, if lit { Redraw::Later } else { Redraw::Keep });
        };
        let stale = self.painted.is_some_and(|painted| now.wrapping_sub(painted) > STALE);
        let redraw = if stale { Redraw::Now } else { Redraw::Later };
        match grown(from, self.pos, now.wrapping_sub(begun)) {
            Some(shown) => (Bar { shown, ..self }, redraw),
            None => (Bar { shown: self.pos, growth: None, moving: lit, resting: self.resting && self.pos != self.high, ..self }, redraw),
        }
    }

    /// 休みのタイマーが届いた。
    ///
    /// # 契約
    /// - 後: 休みのタイマーは要らなくなる。光が流れておらずいっぱいでなければ、光が左の外から流れ始め、動かすタイマーが要る @kani(user_bar_rests) @test(sake::wizard wizprog_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[must_use]
    #[flux_rs::spec(fn(Self) -> Bar)]
    pub const fn rested(self) -> Bar {
        if self.light.is_some() || self.pos == self.high { Bar { resting: false, ..self } } else { Bar { light: Some(-LIGHT_SPAN), moving: true, resting: false, ..self } }
    }

    /// 塗りの右の端が `right` のところに、棒を描く。描いた後の状態と、描く光の左の端。
    ///
    /// # 契約
    /// - 後: 流れている光は一歩進む。塗りの右の端を過ぎれば流れ終わって描かず、いっぱいでなければ休みのタイマーが要る @kani(user_bar_lights) @test(sake::wizard wizprog_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 座標はどの値でも (比べるだけ)
    #[must_use]
    #[flux_rs::spec(fn(Self, i32) -> (Bar, Option<i32>))]
    pub const fn drawn(self, right: i32) -> (Bar, Option<i32>) {
        let Some(light) = self.light else { return (self, None) };
        let light = light.saturating_add(STRIDE);
        if light < right { (Bar { light: Some(light), ..self }, Some(light)) } else { (Bar { light: None, resting: self.resting || self.pos != self.high, ..self }, None) }
    }

    /// 塗りが幅の中で占める割合の、分子と分母。
    ///
    /// # 契約
    /// - 拒む: 空の範囲、32 ビットに収まらない範囲の幅か位置は `None`
    /// - 後: 見せている位置の下端からの距離と、範囲の幅 @test(the_portion_is_within_the_span)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[must_use]
    #[flux_rs::spec(fn(Self) -> Option<Portion>)]
    pub fn portion(self) -> Option<Portion> {
        let span = self.high.checked_sub(self.low).filter(|span| *span > 0)?;
        Some(Portion { gone: self.shown.checked_sub(self.low)?, span })
    }

    /// 範囲。
    ///
    /// # 契約
    /// - 後: `low` と `high` @test(the_portion_is_within_the_span)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[must_use]
    pub const fn limits(self) -> Limits {
        Limits { low: self.low, high: self.high }
    }
}

/// 位置 `from` から `to` へ伸び始めて `elapsed` ミリ秒後に見せる位置。
///
/// # 契約
/// - 拒む: [`SPAN`] ミリ秒経って伸び終わっていれば `None`
/// - 後: まっすぐ伸びる位置 (`from` 以上 `to` 以下) @kani(user_bar_growth) @test(sake::wizard wizprog_matches_japanese_windows)
///
/// 篩型で絞らない: 位置と時間はどの値でも (範囲に収める)
#[must_use]
#[flux_rs::spec(fn(i32, i32, u32) -> Option<i32>)]
fn grown(from: i32, to: i32, elapsed: u32) -> Option<i32> {
    if elapsed >= SPAN {
        return None;
    }
    let (start, end) = (i64::from(from), i64::from(to));
    let gone = end.saturating_sub(start).saturating_mul(i64::from(elapsed)).checked_div(i64::from(SPAN))?;
    i32::try_from(start.saturating_add(gone)).ok()
}

/// 左の端が `light` の光が、右の端が `right` の塗りの上を流れるときの、塗りを明るくする絵の濃さ (255 で割る)。
///
/// # 契約
/// - 後: 光が左の外から右の端まで動く道のりの、進んだ割合の 511 倍の最も近い数 (真ん中なら大きい方) が 255 までならその数、超えれば 511 から引いた数。道のりの外は 0 @kani(user_bar_shares) @test(sake::wizard wizrange_matches_japanese_windows) @test(sake::wizard wizprog_matches_japanese_windows)
///
/// 篩型で絞らない: 座標はどの値でも (飽和する)
#[must_use]
#[flux_rs::spec(fn(Flow) -> u8)]
pub fn share(flow: Flow) -> u8 {
    let Flow { light, right } = flow;
    let (gone, whole) = (i64::from(light.saturating_add(LIGHT_SPAN)), i64::from(right.saturating_add(LIGHT_SPAN)));
    let step = gone.saturating_mul(1022).saturating_add(whole).checked_div(whole.saturating_mul(2)).absent(Absent::DividedByZero, 0);
    let [share, ..] = step.min(511_i64.saturating_sub(step)).clamp(0, 255).to_le_bytes();
    share
}

/// 範囲 `low` から `high` の、MAKELONG の語。
///
/// # 契約
/// - 拒む: 16 ビットに入らない範囲は `None`
/// - 後: 下が下の 16 ビット、上が上の 16 ビット @kani(user_bar_ranges)
///
/// 篩型で絞らない: 範囲はどの値でも (入るかを見るだけ)
#[must_use]
#[flux_rs::spec(fn(Limits) -> Option<u32>)]
pub fn packed(limits: Limits) -> Option<u32> {
    let ([low0, low1], [high0, high1]) = (u16::try_from(limits.low).ok()?.to_le_bytes(), u16::try_from(limits.high).ok()?.to_le_bytes());
    Some(u32::from_le_bytes([low0, low1, high0, high1]))
}

/// [`packed`] の逆: 語 `range` の下と上。
///
/// # 契約
/// - 後: 下の 16 ビットと上の 16 ビット @kani(user_bar_ranges)
///
/// 篩型で絞らない: 語はどの値でも (分けるだけ)
#[must_use]
#[flux_rs::spec(fn(u32) -> Limits)]
pub const fn unpacked(range: u32) -> Limits {
    let [low0, low1, high0, high1] = range.to_le_bytes();
    Limits { low: i32::from_le_bytes([low0, low1, 0, 0]), high: i32::from_le_bytes([high0, high1, 0, 0]) }
}
