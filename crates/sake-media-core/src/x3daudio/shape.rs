//! 番地の幅の欄を持つ X3DAudio の構造体の欄の場所。X3DAUDIO の構造体は 1 バイトに詰めて並ぶ。

use sake_winapi::word::Word;

#[cfg(test)]
mod tests;

/// 一つの幅の構造体の欄の場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shape {
    /// 番地の欄のバイト数。
    pub pointer: u32,
}

/// 幅 `width` の欄の場所。
///
/// # 契約
/// - 後: 番地の欄は 32 ビットで 4 バイト、x64 で 8 バイト @test(prop_the_fields_follow_the_pointers)
#[must_use]
pub const fn shape(width: Word) -> Shape {
    Shape {
        pointer: match width {
            Word::Narrow => 4,
            Word::Wide => 8,
        },
    }
}

impl Shape {
    /// X3DAUDIO_LISTENER の pCone。前は向き・上の向き・位置・速度の四つのベクトル。
    #[must_use]
    pub const fn listener_cone() -> u32 {
        48
    }

    /// X3DAUDIO_EMITTER の四つのベクトル。前は pCone。
    #[must_use]
    pub const fn emitter_vectors(self) -> u32 {
        self.pointer
    }

    /// X3DAUDIO_EMITTER の InnerRadius から ChannelRadius までの四つの値。
    #[must_use]
    pub const fn emitter_values(self) -> u32 {
        self.pointer.saturating_add(48)
    }

    /// X3DAUDIO_EMITTER の番地の欄 `index` (pChannelAzimuths、pVolumeCurve、pLFECurve、pLPFDirectCurve、pLPFReverbCurve、pReverbCurve)。
    #[must_use]
    pub const fn emitter_pointer(self, index: u32) -> u32 {
        self.emitter_values().saturating_add(16).saturating_add(self.pointer.saturating_mul(index))
    }

    /// X3DAUDIO_EMITTER の CurveDistanceScaler と DopplerScaler。
    #[must_use]
    pub const fn emitter_scalers(self) -> u32 {
        self.emitter_pointer(6)
    }

    /// X3DAUDIO_DISTANCE_CURVE の PointCount。前は pPoints。
    #[must_use]
    pub const fn curve_count(self) -> u32 {
        self.pointer
    }

    /// X3DAUDIO_DSP_SETTINGS の SrcChannelCount。前は pMatrixCoefficients と pDelayTimes。
    #[must_use]
    pub const fn settings_counts(self) -> u32 {
        self.pointer.saturating_mul(2)
    }

    /// 設定の答えの欄を、32 ビットの構造体の欄の位置で指せるようにするずれ (二つの番地の欄の広がった分)。
    #[must_use]
    pub const fn answers_shift(self) -> u32 {
        self.pointer.saturating_sub(4).saturating_mul(2)
    }
}
