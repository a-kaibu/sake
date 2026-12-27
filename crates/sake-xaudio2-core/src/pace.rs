//! 一回の拍で一つの声が使う標本の数と、拍をまたいで残る再生の位置。
//!
//! どの標本までを使ったかは GetState の標本の数・OnVoiceProcessingPassStart の
//! バイト数・バッファの終わりの知らせの時に現れ、出す標本の値 ([`crate::resample`]) はその道のりで決まるので、xaudio2_9.dll と同じ幅と順の足し算で求める: 位置の端数は単精度で、
//! 比の端数を一標本ごとに足し、1 を越えたら引く。16 ビットの 1・2 チャンネルだけは、揃った 8 標本ずつを 32 ビットの固定小数点で
//! 進める。答えは guest/xaudiocb.golden と guest/xaudiogap.golden と guest/xaudioend.golden。

#[cfg(kani)]
mod proofs;

use sake_raster::single::{floor_i32, nearest_f32, trunc_i32};
use sake_save::Save;

use crate::units::{Frames, Rate, Ratio};

/// 1 を越えない単精度の端数を整数にする倍率 (2^24)。
const FRACTION: f32 = 16_777_216.0;
/// 32 ビットの固定小数点の一目盛り (2^-32)。
const TICK: f32 = 1.0 / 4_294_967_296.0;
/// 塊の重みの一目盛り (2^-31)。
const WEIGHT: f32 = 1.0 / 2_147_483_648.0;

/// 位置の進め方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Walk {
    /// 一標本ずつ単精度で足す。
    #[save(1)]
    Single,
    /// 16 ビットの 1 チャンネル: 揃った所は 8 標本ずつ (端数は最も近い整数へ)。
    #[save(2)]
    Mono16,
    /// 16 ビットの 2 チャンネル: 揃った所は 8 標本ずつ (端数は切り捨て)。
    #[save(3)]
    Stereo16,
}

/// 拍の間に残る再生の位置。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
#[save(valid = |position: &Position| (0.0..1.0).contains(&position.fraction) && position.lead >= -1)]
pub struct Position {
    /// 標本の間の端数 (0 以上 1 未満)。
    #[save(1)]
    fraction: f32,
    /// 次の拍の初めの標本から数えた、今の標本の番号 (直前の標本を持っていれば -1)。
    #[save(2)]
    lead: i32,
}

impl Position {
    /// 声の初め。
    pub const START: Position = Position { fraction: 0.0, lead: 0 };
}

/// 一回の拍の進み。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
#[save(valid = Pace::positive)]
pub struct Pace {
    /// 出す標本の数。
    #[save(1)]
    frames: Frames,
    /// 出す一標本ごとに進む、声の標本の数。
    #[save(2)]
    step: f32,
    /// 進め方。
    #[save(3)]
    walk: Walk,
}

/// 出す一標本の位置: この拍の使う標本の `index - 1` 番と `index` 番の間の `part` の所 (負の番号は直前の拍の標本)。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// 後ろの標本の番号。
    pub index: i32,
    /// 前の標本からの端数 (0 以上 1 以下)。
    pub part: f32,
}

/// 進んでいる途中の位置。
struct Going {
    /// 端数。
    fraction: f32,
    /// 標本の番号。
    index: i32,
    /// 進めた標本の数。
    done: u32,
    /// 通った所。
    places: Vec<Place>,
}

impl Going {
    /// 一標本進める。
    ///
    /// # 契約
    /// - 後: 番号は `whole` 足した所で、端数が 1 に届けばさらに 1 足して端数から 1 を引く @kani(xaudio2_steps_keep_the_fraction)
    #[flux_rs::spec(fn(&mut Self, i32, f32))]
    fn one(&mut self, whole: i32, part: f32) {
        self.places.push(Place { index: self.index, part: self.fraction });
        self.index = self.index.saturating_add(whole);
        self.fraction += part;
        self.done = self.done.saturating_add(1);
        if self.fraction >= 1.0 {
            self.fraction -= 1.0;
            self.index = self.index.saturating_add(1);
        }
    }
}

/// 端数を 32 ビットの固定小数点にする (下の 8 ビットは 0)。
///
/// # 契約
/// - 後: 24 ビットの整数を 8 ビット上へずらした数。1 チャンネルは最も近い整数 (中央は偶数)、2 チャンネルは切り捨て @kani(xaudio2_ticks_keep_24_bits)
fn ticks(fraction: f32, nearest: bool) -> u32 {
    let scaled = fraction * FRACTION;
    trunc_i32(if nearest { scaled.round_ties_even() } else { scaled }).cast_unsigned().wrapping_shl(8)
}

impl Pace {
    /// 周波数 `rate` に比 `ratio` を掛けた声を、周波数 `out` の `frames` 標本へ混ぜる進み。
    ///
    /// # 契約
    /// - 後: 単精度の商と積の順に丸めた比 (guest/xaudiosrc.golden の odd) @kani(xaudio2_steps_are_positive)
    #[must_use]
    pub fn new(rate: Rate, ratio: Ratio, out: Rate, frames: Frames, walk: Walk) -> Pace {
        Pace { frames, step: nearest_f32(i64::from(rate.hertz())) / nearest_f32(i64::from(out.hertz())) * ratio.value(), walk }
    }

    /// 一標本ごとの進みが、有限の正の数か。
    pub(crate) fn positive(&self) -> bool {
        self.step.is_finite() && self.step > 0.0
    }

    /// 比が 1 で、標本をそのまま使うか。
    ///
    /// # 契約
    /// - 後: 比がちょうど 1 か
    const fn copies(self) -> bool {
        self.step.to_bits() == 0x3F80_0000
    }

    /// 位置 `from` から一回の拍に要る標本の数。
    ///
    /// # 契約
    /// - 後: 比が 1 なら出す数、他は倍精度で足した終わりの位置を切り捨てて、持っている標本の分を引いた数 @kani(xaudio2_needs_reach_the_end)
    #[must_use]
    pub fn need(self, from: Position) -> Frames {
        if self.copies() {
            return self.frames;
        }
        let end = f64::from(from.fraction) + f64::from(self.frames.0) * f64::from(self.step);
        let whole = floor_i32(end);
        Frames(whole.saturating_add(from.lead).saturating_add(1).max(0).cast_unsigned())
    }

    /// 位置 `from` から一回の拍を進め、[`Pace::need`] の標本 `need` を使った後の位置。
    ///
    /// # 契約
    /// - 前: `need` は同じ位置の [`Pace::need`]
    /// - 後: 端数は 0 以上 1 未満、番号は -1 以上。比が 1 なら初め
    #[must_use]
    pub fn after(self, from: Position, need: Frames) -> Position {
        if self.copies() {
            return Position::START;
        }
        let going = self.walked(from);
        let used = need.0.min(i32::MAX.cast_unsigned()).cast_signed();
        Position { fraction: going.fraction, lead: going.index.saturating_sub(used).max(-1) }
    }

    /// 比が 1 でない拍で、位置 `from` から出す標本の位置。比が 1 の拍は、前の拍の端数が残っていても、使う標本をそのまま出すので
    /// 位置は要らない (guest/xaudiorate.golden の late と back)。
    ///
    /// # 契約
    /// - 後: 比が 1 なら `None`、他は出す標本の数だけ並ぶ @test(places_cover_the_pass)
    #[must_use]
    pub fn places(self, from: Position) -> Option<Vec<Place>> {
        (!self.copies()).then(|| self.walked(from).places)
    }

    /// 位置 `from` から一回の拍を進めた道のり。
    fn walked(self, from: Position) -> Going {
        let whole = trunc_i32(self.step);
        let part = self.step - nearest_f32(i64::from(whole));
        let mut going = Going { fraction: from.fraction, index: from.lead, done: 0, places: Vec::new() };
        match self.walk {
            Walk::Single => {}
            Walk::Mono16 => self.blocks(&mut going, (whole, part), (4, true)),
            Walk::Stereo16 => self.blocks(&mut going, (whole, part), (2, false)),
        }
        while going.done < self.frames.0 {
            going.one(whole, part);
        }
        going
    }

    /// 16 ビットの声の、直前の標本を使い終えて書く先が 16 バイトに揃った後の、8 標本ずつの塊。
    ///
    /// # 契約
    /// - 後: 直前の標本を使う間と揃うまで一標本ずつ進めた後、残りの 8 の倍数の標本を固定小数点で進めた位置
    #[flux_rs::spec(fn(Self, &mut Going, (i32, f32), (u32, bool)))]
    fn blocks(self, going: &mut Going, (whole, part): (i32, f32), (aligned, nearest): (u32, bool)) {
        while going.index < 1 && going.done < self.frames.0 {
            going.one(whole, part);
        }
        while !going.done.is_multiple_of(aligned) && self.frames.0.saturating_sub(going.done) > 7 {
            going.one(whole, part);
        }
        let count = self.frames.0.saturating_sub(going.done) & !7;
        if count == 0 {
            return;
        }
        let (start, stride) = (u64::from(ticks(going.fraction, nearest)), u64::from(ticks(part, nearest)));
        for at in 0..count {
            let [l0, l1, l2, l3, h0, h1, h2, h3] = start.saturating_add(stride.saturating_mul(u64::from(at))).to_le_bytes();
            let passed = whole.saturating_mul(at.cast_signed()).saturating_add(u32::from_le_bytes([h0, h1, h2, h3]).cast_signed());
            // 塊では、32 ビットの小数の上 31 ビットを 2^-31 倍して重みにする。
            let weight = nearest_f32(i64::from(u32::from_le_bytes([l0, l1, l2, l3]) >> 1)) * WEIGHT;
            going.places.push(Place { index: going.index.saturating_add(passed), part: weight });
        }
        let total = start.saturating_add(stride.saturating_mul(u64::from(count)));
        let [l0, l1, l2, l3, h0, h1, h2, h3] = total.to_le_bytes();
        let carried = u32::from_le_bytes([h0, h1, h2, h3]).cast_signed();
        going.index = going.index.saturating_add(whole.saturating_mul(count.cast_signed())).saturating_add(carried);
        going.fraction = nearest_f32(i64::from(u32::from_le_bytes([l0, l1, l2, l3]))) * TICK;
        going.done = going.done.saturating_add(count);
    }
}

#[cfg(test)]
mod tests;
