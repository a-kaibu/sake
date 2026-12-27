//! Layer II の量子化の段と、割り当ての表。

use sake_save::Save;
use super::*;

/// 層 II の量子化 (表 3-B.4)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Steps {
    /// 段の数。
    pub(super) levels: u16,
    /// 一つの符号のビット数。
    pub(super) bits: u32,
    /// 三つの標本を一つの符号に詰めるか。
    pub(super) grouped: bool,
}

impl Steps {
    /// 倍率の符号 `scale` (6 ビット) での 1 段の大きさ (16 ビットの標本の単位)。
    ///
    /// # 契約
    /// - 後: 65536 / 段の数 * 2^(1 - `scale`/3) (表 3-B.1) を小数 9 桁に丸めた大きさ。予約の符号 63 は 0 @test(scales_fall_by_a_third_of_a_power)
    pub(super) fn unit(self, scale: u32) -> f32 {
        let base = match scale % 3 {
            _ if scale >= 63 => return 0.0,
            0 => 2.0,
            1 => 1.587_401_051_968_199_4,
            _ => 1.259_921_049_894_873_2,
        };
        // 段の数を覆う 2 の冪で割った (1 に近い) 大きさを丸めてから、標本の単位へ戻す。
        let cover = f64::from(u32::from(self.levels).next_power_of_two());
        decimal(base / f64::from(1_u32.wrapping_shl(scale / 3)) * cover / f64::from(self.levels)) * decimal(65_536.0 / cover)
    }

    /// 中央の段から `code` 番目の段までの段の数。
    ///
    /// # 契約
    /// - 後: `code` - (段の数 - 1) / 2 @test(frames_decode_to_the_measured_samples)
    pub(super) fn centred(self, code: u16) -> f32 {
        f32::from(code) - f32::from(self.levels / 2)
    }
}

/// `bits` ビットに三つを詰めた `levels` 段。
///
/// # 契約
/// - 後: 詰めた量子化 @test(frames_decode_to_the_measured_samples)
pub(super) const fn grouped(levels: u16, bits: u32) -> Steps {
    Steps { levels, bits, grouped: true }
}

/// 一つずつの `levels` 段 (2^`bits` - 1)。
///
/// # 契約
/// - 後: 詰めない量子化 @test(frames_decode_to_the_measured_samples)
pub(super) const fn single(levels: u16, bits: u32) -> Steps {
    Steps { levels, bits, grouped: false }
}

/// 全ての量子化 (表 3-B.4)、粗い順。
pub(super) const S3: Steps = grouped(3, 5);

pub(super) const S5: Steps = grouped(5, 7);

pub(super) const S7: Steps = single(7, 3);

pub(super) const S9: Steps = grouped(9, 10);

pub(super) const S15: Steps = single(15, 4);

pub(super) const S31: Steps = single(31, 5);

pub(super) const S63: Steps = single(63, 6);

pub(super) const S127: Steps = single(127, 7);

pub(super) const S255: Steps = single(255, 8);

pub(super) const S511: Steps = single(511, 9);

pub(super) const S1023: Steps = single(1023, 10);

pub(super) const S2047: Steps = single(2047, 11);

pub(super) const S4095: Steps = single(4095, 12);

pub(super) const S8191: Steps = single(8191, 13);

pub(super) const S16383: Steps = single(16_383, 14);

pub(super) const S32767: Steps = single(32_767, 15);

pub(super) const S65535: Steps = single(65_535, 16);

/// 一つの副帯域の、割り当ての符号 (1 から) の量子化。符号のビット数は (数 + 1) の 2 の対数。
pub(super) type Choices = &'static [Steps];

/// 副帯域ごとの量子化の選び方 (表 3-B.2)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Layout {
    /// 表 3-B.2a (27 個の副帯域)。
    #[save(1)]
    A,
    /// 表 3-B.2b (30 個)。
    #[save(2)]
    B,
    /// 表 3-B.2c (8 個)。
    #[save(3)]
    C,
    /// 表 3-B.2d (12 個)。
    #[save(4)]
    D,
}

impl Layout {
    /// 表の中身: (選び方, 続く副帯域の数)。
    pub(super) const fn choices(self) -> &'static [(Choices, usize)] {
        match self {
            Layout::A => &[(FINE, 3), (MIDDLE, 8), (COARSE, 12), (COARSEST, 4)],
            Layout::B => &[(FINE, 3), (MIDDLE, 8), (COARSE, 12), (COARSEST, 7)],
            Layout::C => &[(NARROW, 2), (NARROWEST, 6)],
            Layout::D => &[(NARROW, 2), (NARROWEST, 10)],
        }
    }
}

/// 高いビットレートの低い副帯域。
pub(super) const FINE: Choices = &[S3, S7, S15, S31, S63, S127, S255, S511, S1023, S2047, S4095, S8191, S16383, S32767, S65535];

/// 高いビットレートの中の副帯域。
pub(super) const MIDDLE: Choices = &[S3, S5, S7, S9, S15, S31, S63, S127, S255, S511, S1023, S2047, S4095, S8191, S65535];

/// 高いビットレートの高い副帯域。
pub(super) const COARSE: Choices = &[S3, S5, S7, S9, S15, S31, S65535];

/// 高いビットレートの最も高い副帯域。
pub(super) const COARSEST: Choices = &[S3, S5, S65535];

/// 低いビットレートの低い副帯域。
pub(super) const NARROW: Choices = &[S3, S5, S9, S15, S31, S63, S127, S255, S511, S1023, S2047, S4095, S8191, S16383, S32767];

/// 低いビットレートのほかの副帯域。
pub(super) const NARROWEST: Choices = &[S3, S5, S9, S15, S31, S63, S127];
