//! IWICBitmapEncoder と IWICBitmapFrameEncode の状態と、呼び出しの順の決まり。
//!
//! 全て Windows 実機 (guest/wicencbmp.golden) で測った。書き出せる形式は BMP。
//! - エンコーダーは、流れを受け取る前・断られた後・書き先を持つ三つの形。キャッシュの作り方が 2 (NoCache) でない初期化を
//!   断られたエンコーダーは、その後の初期化を全て E_INVALIDARG にする。
//! - 絵は一つだけで、大きさ・形式・パレット・解像度は、一行でも書くと変えられない。

use sake_image::Size;
use sake_save::Save;
use sake_winapi::args::{ComObject, EnumNumber};

use crate::decoder::state::Tap;
use crate::refusal::Refusal;

mod asking;
pub mod bmp;
pub mod calls;
pub mod frame;
pub mod pixel;
pub mod sourcing;
#[cfg(test)]
mod tests;
pub mod writing;

pub use pixel::Pixel;

/// WICBitmapEncoderNoCache。
const NO_CACHE: u32 = 2;

/// 書き先。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub enum Setup {
    /// 流れを受け取る前。
    #[default]
    Fresh,
    /// キャッシュの作り方を断った後。
    Spoiled,
    /// 流れへ書く。
    Writing(Tap),
}

/// 作っている途中の絵。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Draft {
    /// SetSize の大きさ。
    pub size: Option<Size>,
    /// SetPixelFormat で決まった画素の形式。
    pub pixel: Option<Pixel>,
    /// 1 メートルの画素数 (横と縦)。決めていなければ 0。
    pub density: [u32; 2],
    /// SetPalette の色。
    pub colors: Vec<u32>,
    /// 書いた行の数。
    pub written: u32,
}

/// 絵の段階。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub enum Stage {
    /// Initialize の前。
    #[default]
    Blank,
    /// 大きさや画素を受け取る。
    Open(Draft),
    /// Commit の後。
    Done,
}

/// エンコーダーの状態。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Encoding {
    /// 書き先。
    pub setup: Setup,
    /// 作った絵。作る前は `None`。
    pub frame: Option<Stage>,
    /// エンコーダーを Commit したか。
    pub committed: bool,
}

impl Encoding {
    /// 書き先の流れ。
    ///
    /// # Errors
    ///
    /// 流れを受け取る前は NOTINITIALIZED。
    ///
    /// # 契約
    /// - 後: 受け取った流れ @test(calls_are_refused_out_of_order)
    pub const fn sink(&self) -> Result<Tap, Refusal> {
        match self.setup {
            Setup::Writing(tap) => Ok(tap),
            Setup::Fresh | Setup::Spoiled => Err(Refusal::NotInitialized),
        }
    }

    /// 流れ `stream` とキャッシュの作り方 `cache` の初期化を受けられるか。断るキャッシュの作り方は覚える。
    ///
    /// # Errors
    ///
    /// 二度目は WRONGSTATE、流れの NULL と断られた後は E_INVALIDARG、NoCache でない作り方は UNSUPPORTEDOPERATION。
    ///
    /// # 契約
    /// - 後: 受けられれば `Ok` @test(a_refused_cache_option_spoils_the_encoder)
    pub const fn admit(&mut self, stream: ComObject, cache: EnumNumber) -> Result<(), Refusal> {
        match self.setup {
            Setup::Writing(_) => Err(Refusal::WrongState),
            Setup::Spoiled => Err(Refusal::InvalidArgument),
            Setup::Fresh if stream.0 == 0 => Err(Refusal::InvalidArgument),
            Setup::Fresh if cache.0 != NO_CACHE => {
                self.setup = Setup::Spoiled;
                Err(Refusal::UnsupportedOperation)
            }
            Setup::Fresh => Ok(()),
        }
    }

    /// 新しい絵を作れるか。
    ///
    /// # Errors
    ///
    /// 流れを受け取る前は NOTINITIALIZED、Commit した絵があれば UNSUPPORTEDOPERATION、作りかけの絵があれば WRONGSTATE。
    ///
    /// # 契約
    /// - 後: 作れれば `Ok` @test(calls_are_refused_out_of_order)
    pub fn room_for_frame(&self) -> Result<(), Refusal> {
        self.sink()?;
        match self.frame {
            None => Ok(()),
            Some(Stage::Done) => Err(Refusal::UnsupportedOperation),
            Some(Stage::Blank | Stage::Open(_)) => Err(Refusal::WrongState),
        }
    }

    /// エンコーダーの Commit。
    ///
    /// # Errors
    ///
    /// 二度目と Commit していない絵があれば WRONGSTATE、流れを受け取る前は NOTINITIALIZED、絵が無ければ FRAMEMISSING。
    ///
    /// # 契約
    /// - 後: Commit 済みになる @test(calls_are_refused_out_of_order)
    pub fn commit(&mut self) -> Result<(), Refusal> {
        if self.committed {
            return Err(Refusal::WrongState);
        }
        self.sink()?;
        match self.frame {
            None => Err(Refusal::FrameMissing),
            Some(Stage::Blank | Stage::Open(_)) => Err(Refusal::WrongState),
            Some(Stage::Done) => {
                self.committed = true;
                Ok(())
            }
        }
    }

    /// 絵の段階。
    ///
    /// # Errors
    ///
    /// エンコーダーを Commit した後は WRONGSTATE、絵が無ければ NOTINITIALIZED。
    ///
    /// # 契約
    /// - 後: 作った絵の段階 @test(calls_are_refused_out_of_order)
    pub fn stage(&mut self) -> Result<&mut Stage, Refusal> {
        if self.committed {
            return Err(Refusal::WrongState);
        }
        self.frame.as_mut().ok_or(Refusal::NotInitialized)
    }
}

impl Stage {
    /// Initialize。
    ///
    /// # Errors
    ///
    /// 二度目は WRONGSTATE。
    ///
    /// # 契約
    /// - 後: 空の絵を受け取り始める @test(calls_are_refused_out_of_order)
    pub fn open(&mut self) -> Result<(), Refusal> {
        if !matches!(self, Stage::Blank) {
            return Err(Refusal::WrongState);
        }
        *self = Stage::Open(Draft::default());
        Ok(())
    }

    /// 作りかけの絵。
    ///
    /// # Errors
    ///
    /// Initialize の前は NOTINITIALIZED、Commit の後は WRONGSTATE。
    ///
    /// # 契約
    /// - 後: 作りかけの絵を貸す @test(calls_are_refused_out_of_order)
    pub const fn draft(&mut self) -> Result<&mut Draft, Refusal> {
        match self {
            Stage::Blank => Err(Refusal::NotInitialized),
            Stage::Open(draft) => Ok(draft),
            Stage::Done => Err(Refusal::WrongState),
        }
    }

    /// 絵の Commit。大きさを決めていない絵は、行が無くてもよい。
    ///
    /// # Errors
    ///
    /// Initialize の前と二度目は WRONGSTATE、行が足りなければ UNEXPECTEDSIZE。
    ///
    /// # 契約
    /// - 後: 絵は Commit 済みになる @test(a_frame_commits_once_its_lines_are_written)
    pub fn commit(&mut self) -> Result<(), Refusal> {
        let Stage::Open(draft) = self else { return Err(Refusal::WrongState) };
        if draft.size.is_some_and(|size| draft.written < size.height) {
            return Err(Refusal::UnexpectedSize);
        }
        *self = Stage::Done;
        Ok(())
    }
}

impl Draft {
    /// 一行も書いていない絵。
    ///
    /// # Errors
    ///
    /// 書いた後は WRONGSTATE。
    ///
    /// # 契約
    /// - 後: 書く前なら自分 @test(written_lines_freeze_the_picture)
    pub const fn unwritten(&mut self) -> Result<&mut Draft, Refusal> {
        if self.written != 0 { Err(Refusal::WrongState) } else { Ok(self) }
    }
}
