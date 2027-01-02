//! IWICBitmapEncoder と IWICBitmapFrameEncode の状態と、呼び出しの順の決まり。
//!
//! 全て Windows 実機 (guest/wicencbmp.golden・wicencpng.golden・wicencjpg.golden・wicencgif.golden) で測った。書き出せる形式は
//! BMP・PNG・JPEG・GIF。
//! - エンコーダーは、流れを受け取る前・断られた後・書き先を持つ三つの形。キャッシュの作り方が 2 (NoCache) でない初期化を
//!   断られたエンコーダーは、その後の初期化を全て E_INVALIDARG にする。
//! - 絵は GIF のほかは一つだけで、大きさ・形式・パレット・解像度は、一行でも書くと変えられない。

use sake_image::gif_write;
use sake_image::png_write::END_ONLY;
use sake_save::Save;
use sake_winapi::args::{ComObject, EnumNumber};

use crate::decoder::state::Tap;
use crate::refusal::Refusal;

mod asking;
pub mod bag;
pub mod bmp;
pub mod calls;
mod chosen;
pub mod frame;
pub mod gif;
pub mod jpeg;
mod notice;
pub mod options;
mod owned;
pub mod pixel;
pub mod png;
pub mod sourcing;
mod stage;
#[cfg(test)]
mod tests;
pub mod writing;

pub use chosen::Chosen;
pub use owned::FrameId;
pub use pixel::Pixel;
pub use stage::{Coder, Draft, Stage};

/// WICBitmapEncoderNoCache。
const NO_CACHE: u32 = 2;

/// 入れ物の形式。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub enum Container {
    /// BMP。
    #[default]
    Bmp,
    /// PNG。
    Png,
    /// JPEG。
    Jpeg,
    /// GIF。
    Gif,
}

impl Container {
    /// 絵の辺の上限。
    ///
    /// # 契約
    /// - 後: PNG と GIF は 65535、JPEG は 65500、BMP は 32 ビットの全て @test(sake::guests wicencjpg::the_default_host_matches_windows) @test(sake::guests wicencgif::the_default_host_matches_windows)
    #[must_use]
    pub const fn largest_side(self) -> u32 {
        match self {
            Container::Bmp => u32::MAX,
            Container::Png | Container::Gif => 0xffff,
            Container::Jpeg => jpeg::LARGEST_SIDE,
        }
    }
}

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

/// エンコーダーの状態。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Encoding {
    /// 書き先。
    pub setup: Setup,
    /// 作った絵。作る前は `None`。
    pub frame: Option<Stage>,
    /// エンコーダーを Commit したか。
    pub committed: bool,
    /// 入れ物の形式。
    pub container: Container,
    /// Commit の書き出しに失敗したか。
    pub failed: bool,
    /// JPEG の区切りを流れが受け取らなかったか。
    pub lost: bool,
    /// 作った絵の数。最後に作った絵の番号。
    pub frames: u32,
    /// GIF のファイル全体の状態。
    pub gif: gif::Book,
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

    /// 新しい絵を作り、その番号を返す。
    ///
    /// # 契約
    /// - 後: 空の段階の絵が今の絵になる @test(a_gif_takes_frame_after_frame)
    pub fn adopt(&mut self) -> u32 {
        self.frame = Some(Stage::Blank);
        self.frames = self.frames.saturating_add(1);
        self.frames
    }

    /// 作り終えた GIF の絵の画素。GIF のほかと、行を書いていない絵は `None`。
    ///
    /// # 契約
    /// - 後: 一度だけ返す @test(a_gif_takes_frame_after_frame)
    pub fn pixels(&mut self) -> Option<Vec<u8>> {
        let Some(Stage::Done(writer)) = &mut self.frame else { return None };
        if self.container != Container::Gif {
            return None;
        }
        writer.take().and_then(Coder::finish)
    }

    /// 新しい絵を作れるか。
    ///
    /// # Errors
    ///
    /// 流れを受け取る前は NOTINITIALIZED、GIF のほかで Commit した絵があれば UNSUPPORTEDOPERATION、作りかけの絵があれば WRONGSTATE。
    ///
    /// # 契約
    /// - 後: 作れれば `Ok` @test(calls_are_refused_out_of_order)
    pub fn room_for_frame(&self) -> Result<(), Refusal> {
        self.sink()?;
        match self.frame {
            None => Ok(()),
            Some(Stage::Done(_)) if matches!(self.container, Container::Gif) => Ok(()),
            Some(Stage::Done(_)) => Err(Refusal::UnsupportedOperation),
            Some(Stage::Blank | Stage::Open(_)) => Err(Refusal::WrongState),
        }
    }

    /// エンコーダーの Commit の始め。書き足すバイトがあれば返し、書けたら [`Encoding::closed`] を呼ぶ。無ければここで終える。
    ///
    /// # Errors
    ///
    /// 二度目と Commit していない絵があれば WRONGSTATE、流れを受け取る前は NOTINITIALIZED、絵が無ければ FRAMEMISSING、PNG の前の
    /// 書き出しに失敗していれば STREAMWRITE。JPEG の区切りを失っていれば INTERNALERROR。
    ///
    /// # 契約
    /// - 後: BMP は Commit 済みになり、PNG は残りのファイル、見出しを書いた GIF は終わりの印を返す @test(calls_are_refused_out_of_order) @test(sake::guests wicencpng::the_default_host_matches_windows) @test(a_gif_takes_frame_after_frame)
    pub fn commit(&mut self) -> Result<Option<Vec<u8>>, Refusal> {
        if self.committed {
            return Err(Refusal::WrongState);
        }
        self.sink()?;
        if self.lost {
            return Err(Refusal::Internal);
        }
        let writer = match &mut self.frame {
            None => return Err(Refusal::FrameMissing),
            Some(Stage::Blank | Stage::Open(_)) => return Err(Refusal::WrongState),
            Some(Stage::Done(writer)) => writer,
        };
        match self.container {
            Container::Bmp => {
                self.committed = true;
                Ok(None)
            }
            Container::Png | Container::Jpeg | Container::Gif if self.failed => Err(Refusal::StreamWrite),
            Container::Gif if !self.gif.headed() => {
                self.committed = true;
                Ok(None)
            }
            Container::Gif => {
                self.failed = true;
                Ok(Some(vec![gif_write::TRAILER]))
            }
            Container::Png | Container::Jpeg => {
                let rest = match writer.take() {
                    Some(writer) => writer.finish().ok_or(Refusal::UnexpectedSize)?,
                    None if self.container == Container::Png => END_ONLY.to_vec(),
                    // 大きさを決めていない絵の JPEG は、何も書かない。
                    None => {
                        self.committed = true;
                        return Ok(None);
                    }
                };
                // 書けたと知らされるまでは、失敗したことにしておく。
                self.failed = true;
                Ok(Some(rest))
            }
        }
    }

    /// [`Encoding::commit`] の返したバイトを書けた。
    ///
    /// # 契約
    /// - 後: Commit 済みになる @test(sake::guests wicencpng::the_default_host_matches_windows)
    pub const fn closed(&mut self) {
        (self.committed, self.failed) = (true, false);
    }

    /// 作りかけの絵と、GIF のファイル全体の状態。
    ///
    /// # Errors
    ///
    /// [`Encoding::stage`] と [`Stage::draft`] の拒み。
    ///
    /// # 契約
    /// - 後: 両方を同時に貸す @test(a_gif_takes_frame_after_frame)
    pub fn feeding(&mut self) -> Result<(&mut Draft, &mut gif::Book), Refusal> {
        if self.committed && self.container != Container::Gif {
            return Err(Refusal::WrongState);
        }
        let draft = self.frame.as_mut().ok_or(Refusal::NotInitialized)?.draft()?;
        Ok((draft, &mut self.gif))
    }

    /// 絵の段階。
    ///
    /// # Errors
    ///
    /// GIF のほかはエンコーダーを Commit した後は WRONGSTATE、絵が無ければ NOTINITIALIZED。
    ///
    /// # 契約
    /// - 後: 作った絵の段階 @test(calls_are_refused_out_of_order)
    pub fn stage(&mut self) -> Result<&mut Stage, Refusal> {
        if self.committed && self.container != Container::Gif {
            return Err(Refusal::WrongState);
        }
        self.frame.as_mut().ok_or(Refusal::NotInitialized)
    }
}
