//! 画素の形式の変換器 (IWICFormatConverter) の状態。

use std::rc::Rc;

use sake_image::{Converting, Errors, Palette, Size};
use sake_save::Save;

use crate::holds::Kind;
use crate::refusal::Refusal;
use sake_image::Refused;

pub mod calls;
mod choosing;
pub mod initializing;
pub mod outside;

pub use choosing::{chosen_dither, clears, target_colors};
#[cfg(test)]
mod tests;

/// 変換器の状態。
#[derive(Debug, Save)]
pub enum Converter {
    /// 初期化の前。
    New,
    /// 初期化していない源を断った後 (その源の参照を一つ持つ)。もう一度初期化でき、そのとき古い参照は減らさない。
    Refused(u32),
    /// 源を決めた後で初期化を断った (源の参照を二つ持つ)。
    Broken(u32),
    /// 初期化した。
    Ready(Ready),
    /// ゲストの作った源の、大きさか形式を聞くところで断った後 (源の参照を一つ持つ)。[`Converter::Refused`] と同じように扱う。
    RefusedOutside(u32),
    /// ゲストの作った源を決めた後で断った (源の参照を二つ持つ)。
    BrokenOutside(u32),
    /// ゲストの作った CMYK の源を bgra32 にする準備の後で断った (源の参照を三つ持つ)。
    BrokenInked(u32),
}

/// CopyPalette の答え。
#[derive(Clone, Debug, Save)]
pub enum Shown {
    /// 持たない。
    None,
    /// 源のパレット。
    Source(u32),
    /// 渡されたパレットの物 (参照を一つ持ち、後の書き換えも見える)。
    Given(u32),
    /// 自分のパレット。
    Own(Palette),
}

/// 初期化した変換器がゲストの作った源に持つ参照の数。
pub const OUTSIDE_HOLDS: usize = 3;

/// 初期化した変換器。
#[derive(Debug, Save)]
pub struct Ready {
    /// 源。
    pub source: u32,
    /// 源の種類。
    pub kind: Kind,
    /// 変換。
    pub conversion: Rc<Converting>,
    /// 前の写しから引き継ぐディザの誤差。
    pub errors: Errors,
    /// CopyPalette の答え。
    pub palette: Shown,
    /// ゲストの作った源なら、初期化のときにその答えた大きさ。
    pub outside: Option<Size>,
}

impl Converter {
    /// 初期化した中身。
    ///
    /// # Errors
    ///
    /// 初期化していないか、初期化を断った後なら `WrongState`。
    ///
    /// # 契約
        /// - 後: 初期化した中身を貸す @test(sake_windowscodecs_core::converting::tests::the_holds_follow_the_state) @test(sake::guests wicfactory::the_default_host_matches_windows) @test(sake_windowscodecs_core::converting::tests::the_holds_follow_the_state) @test(sake::guests wicedge::the_default_host_matches_windows)
    pub const fn ready(&self) -> Result<&Ready, Refusal> {
        match self {
            Converter::New | Converter::Refused(_) | Converter::Broken(_) | Converter::RefusedOutside(_) | Converter::BrokenOutside(_) | Converter::BrokenInked(_) => Err(Refusal::WrongState),
            Converter::Ready(ready) => Ok(ready),
        }
    }

    /// まだ初期化できること: 初期化の前か、源を断っただけ。
    ///
    /// # Errors
    ///
    /// 初期化した後と、使えなくなった後は WINCODEC_ERR_WRONGSTATE。
    ///
    /// # 契約
    /// - 後: 何も変えない @test(sake_windowscodecs_core::converting::tests::the_holds_follow_the_state) @test(sake::guests wicguestconv::the_default_host_matches_windows)
    pub const fn open(&self) -> Result<(), Refusal> {
        match self {
            Converter::New | Converter::Refused(_) | Converter::RefusedOutside(_) => Ok(()),
            Converter::Broken(_) | Converter::Ready(_) | Converter::BrokenOutside(_) | Converter::BrokenInked(_) => Err(Refusal::WrongState),
        }
    }

    /// ゲストの作った源を持っていれば、その番地と持つ参照の数。
    ///
    /// # 契約
    /// - 後: 断った後は一つから三つ、初期化した後は三つ @test(sake_windowscodecs_core::converting::tests::the_holds_follow_the_state) @test(sake::guests wicguestconv::the_default_host_matches_windows) @test(sake_windowscodecs_core::converting::tests::the_holds_follow_the_state) @test(sake::guests wicguestcut::the_default_host_matches_windows)
    #[must_use]
    pub const fn outside(&self) -> Option<(u32, usize)> {
        match self {
            Converter::New | Converter::Refused(_) | Converter::Broken(_) => None,
            Converter::RefusedOutside(source) => Some((*source, 1)),
            Converter::BrokenOutside(source) => Some((*source, 2)),
            Converter::BrokenInked(source) => Some((*source, 3)),
            Converter::Ready(ready) => match ready.outside {
                Some(_) => Some((ready.source, OUTSIDE_HOLDS)),
                None => None,
            },
        }
    }

    /// 持っている参照。
    ///
    /// # 契約
    /// - 後: 源への参照を、初期化していない源を断った後は一つ、使えなくなった後は二つ、他は [`Kind::converter_holds`] の数と、渡されたパレットへの参照 @test(sake_windowscodecs_core::converting::tests::the_holds_follow_the_state) @test(sake::guests wicedge::the_default_host_matches_windows) @test(sake_windowscodecs_core::converting::tests::the_holds_follow_the_state) @test(sake::guests wicwrap::the_default_host_matches_windows)
    #[must_use]
    pub fn holds(&self) -> Vec<u32> {
        match self {
            // ゲストの作った源の参照は、消すときにゲストの Release を呼ぶ ([`Converter::outside`])。
            Converter::New | Converter::RefusedOutside(_) | Converter::BrokenOutside(_) | Converter::BrokenInked(_) => Vec::new(),
            Converter::Refused(source) => vec![*source],
            Converter::Broken(source) => vec![*source; 2],
            Converter::Ready(ready) => {
                let converts = ready.conversion.from() != ready.conversion.to();
                let mut held = if ready.outside.is_some() { Vec::new() } else { vec![ready.source; ready.kind.converter_holds(converts)] };
                if let Shown::Given(palette) = ready.palette {
                    held.push(palette);
                }
                held
            }
        }
    }
}

/// 変換を作れない訳の、失敗の答え。
///
/// # 契約
/// - 後: 源のパレットは WINCODEC_ERR_PALETTEUNAVAILABLE、先のパレットと並べるディザは E_INVALIDARG @kani(wic_scaler_refusals_stop) @test(sake::guests wicconvert::the_default_host_matches_windows) @test(sake::guests wicdither::the_default_host_matches_windows)
#[must_use]
pub const fn refusal(refused: Refused) -> Refusal {
    match refused {
        Refused::SourcePalette => Refusal::PaletteUnavailable,
        Refused::TargetPalette | Refused::Pattern => Refusal::InvalidArgument,
    }
}
