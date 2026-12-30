//! 大きさの変換 (IWICBitmapScaler) の状態。

use std::rc::Rc;

pub use sake_image::Interpolation;
use sake_image::{Format, Held, ScaleRefused, Scaler, Shrink};
use sake_save::Save;

use crate::answering::Stop;
use crate::cases::WindowscodecsCase;
use crate::converting::refusal;
use crate::holds::Kind;
use crate::refusal::Refusal;

pub mod calls;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 大きさの変換の状態。
#[derive(Debug, Save)]
pub enum State {
    /// 初期化の前。
    New,
    /// 知らない補間を断った後。形式だけは決まっている。
    Refused(Format),
    /// 初期化した。
    Ready(Scaling),
}

impl State {
    /// 初期化した中身。
    ///
    /// # Errors
    ///
    /// 初期化していなければ `NotInitialized`。
    ///
    /// # 契約
    /// - 後: 初期化した中身を貸す @test(sake_windowscodecs_core::scaling::tests::only_a_ready_scaler_scales)
    pub const fn ready(&self) -> Result<&Scaling, Refusal> {
        match self {
            State::New | State::Refused(_) => Err(Refusal::NotInitialized),
            State::Ready(scaling) => Ok(scaling),
        }
    }

    /// GetPixelFormat の答える形式。
    ///
    /// # 契約
    /// - 拒む: 初期化の前なら `None`
    /// - 後: 決まった形式 @test(sake_windowscodecs_core::scaling::tests::only_a_ready_scaler_scales)
    #[must_use]
    pub fn format(&self) -> Option<Format> {
        match self {
            State::New => None,
            State::Refused(format) => Some(*format),
            State::Ready(scaling) => Some(scaling.scaler.format()),
        }
    }
}

/// 初期化した大きさの変換。
#[derive(Debug, Save)]
pub struct Scaling {
    /// 源。
    pub source: u32,
    /// 源の種類。
    pub kind: Kind,
    /// 答える形式が源の形式と違うか。
    pub converts: bool,
    /// 源を読む割合。JPEG の絵だけは、答えの大きさに足りるまで縮めて読む。
    pub shrink: Shrink,
    /// 計算。
    pub scaler: Rc<Scaler>,
    /// 絵を読む物が答えと同じ大きさで渡し、計算せずにそのまま写すか。
    pub direct: bool,
    /// 前の CopyPixels から残る源の行。
    pub held: Held,
}

impl Scaling {
    /// 持っている参照。
    ///
    /// # 契約
    /// - 後: [`Kind::scaler_holds`] の数の、源への参照 @test(sake_windowscodecs_core::scaling::tests::only_a_ready_scaler_scales) @test(sake::guests wicscaler::the_default_host_matches_windows)
    #[must_use]
    pub fn holds(&self) -> Vec<u32> {
        vec![self.source; self.kind.scaler_holds(self.converts)]
    }
}

/// 一行を聞く幅が、読む左端から源の右端までの形式か。
///
/// # 契約
/// - 後: 8 ビットの青緑赤の形式と灰色 @test(sake::guests wicguestscale::the_default_host_matches_windows)
#[must_use]
pub const fn native(format: Format) -> bool {
    matches!(format, Format::Gray8 | Format::Bgr24 | Format::Rgb24 | Format::Bgr32 | Format::Bgra32 | Format::Pbgra32)
}

/// 計算を作れない訳を、止まる訳にする。
pub(crate) fn scaler_refused(refused: ScaleRefused) -> Stop {
    let case = match refused {
        ScaleRefused::Conversion(refused) => return Stop::Refused(refusal(refused)),
        ScaleRefused::FloatAnswer => WindowscodecsCase::FloatScaler,
        ScaleRefused::Extent => WindowscodecsCase::HugeScaler,
    };
    Stop::Halted(sake_winapi::step::Halt::Refused(case.into()))
}

/// WICBitmapInterpolationMode の値の補間。
///
/// # 契約
/// - 拒む: 5 から 0x7ffffffc は `InvalidArgument` @kani(wic_interpolation_modes)
/// - 後: 0 から 4 は宣言の順、0x7ffffffd からは面積の平均 @kani(wic_interpolation_modes) @test(sake::guests wicscaler::the_default_host_matches_windows)
///
/// # Errors
///
/// 受けない値は `InvalidArgument`。
pub const fn interpolation(mode: u32) -> Result<Interpolation, Refusal> {
    match mode {
        0 => Ok(Interpolation::Nearest),
        1 => Ok(Interpolation::Linear),
        2 => Ok(Interpolation::Cubic),
        3 | 0x7FFF_FFFD.. => Ok(Interpolation::Fant),
        4 => Ok(Interpolation::HighQualityCubic),
        5..=0x7FFF_FFFC => Err(Refusal::InvalidArgument),
    }
}
