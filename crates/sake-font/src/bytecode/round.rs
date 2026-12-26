//! 距離の丸め方 (RTG・RTHG・RTDG・RDTG・RUTG・ROFF・SROUND・S45ROUND)。

use sake_raster::division::floor_div;

/// 丸め方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Round {
    /// 丸めない (ROFF)。
    Off,
    /// 画素の境へ (RTG)。
    Grid,
    /// 画素の中央へ (RTHG)。
    Half,
    /// 半画素の境へ (RTDG)。
    Double,
    /// 下の画素の境へ (RDTG)。
    Down,
    /// 上の画素の境へ (RUTG)。
    Up,
    /// SROUND と S45ROUND の周期・位相・しきい値。
    Super {
        /// 周期。
        period: i64,
        /// 位相。
        phase: i64,
        /// しきい値。
        threshold: i64,
        /// S45ROUND (周期が 2 の冪でなく、割り算は 0 の方へ)。
        slanted: bool,
    },
}

impl Round {
    /// SROUND (`slanted` なら S45ROUND) の引数 `code` の丸め方。
    ///
    /// # 契約
    /// - 後: OpenType の仕様の周期・位相・しきい値を 26.6 にした値 @test(the_super_round_reads_its_parts)
    ///
    /// 篩型で絞らない: 引数はどの値でも (下の 8 ビットだけを読む)
    pub const fn superior(code: i64, slanted: bool) -> Round {
        // 周期の元: 1 画素 (S45ROUND は √2/2 画素) の 2.14。
        let base: i64 = if slanted { 0x2D41 } else { 0x4000 };
        let period = match code & 0xC0 {
            0 => base / 2,
            0x80 => base.saturating_mul(2),
            _ => base,
        };
        let phase = match code & 0x30 {
            0 => 0,
            0x10 => period / 4,
            0x20 => period / 2,
            _ => period.saturating_mul(3) / 4,
        };
        let threshold = match code & 0x0F {
            0 => period.saturating_sub(1),
            eighths => eighths.saturating_sub(4).saturating_mul(period) / 8,
        };
        Round::Super { period: period >> 8, phase: phase >> 8, threshold: threshold >> 8, slanted }
    }

    /// 距離 `distance` (26.6) を丸めた値。符号は変えない。
    ///
    /// # 契約
    /// - 拒む: 溢れるか周期が 0 なら `None`
    /// - 後: 大きさを丸めて元の符号を付けた値 @test(the_rounding_keeps_the_sign) @kani(gdi_bytecode_rounding)
    ///
    /// 篩型で絞らない: 距離はどの値でも (溢れは断る)
    pub fn of(self, distance: i64) -> Option<i64> {
        let size = distance.checked_abs()?;
        let down = |value: i64, step: i64| floor_div(value, step).checked_mul(step);
        let rounded = match self {
            Round::Off => size,
            Round::Grid => down(size.checked_add(32)?, 64)?,
            Round::Half => down(size, 64)?.checked_add(32)?,
            Round::Double => down(size.checked_add(16)?, 32)?,
            Round::Down => down(size, 64)?,
            Round::Up => down(size.checked_add(63)?, 64)?,
            Round::Super { period, phase, threshold, slanted } => {
                let shifted = if distance < 0 { threshold.checked_sub(phase)?.checked_add(size)? } else { size.checked_add(threshold)?.checked_sub(phase)? };
                let whole = if slanted { shifted.checked_div(period)?.checked_mul(period)? } else { (period > 0).then(|| down(shifted, period))?? };
                let value = whole.checked_add(phase)?;
                if value < 0 { phase } else { value }
            }
        };
        if distance < 0 { rounded.checked_neg() } else { Some(rounded) }
    }
}
