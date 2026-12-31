//! 読んだファイルで答える、デコーダーと絵の方法。

use sake_image::Palette;
use sake_winapi::portable::WordOut;
use sake_winapi::args::{ComObject, DataLength};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::guestly::pointed;
use crate::answering::{Stop, foreign, given, settled, told_guid};
use crate::cases::WindowscodecsCase;
use crate::refusal::Refusal;

#[cfg(test)]
mod tests;

/// 絵の縮小の絵が、ファイルのどこにありうるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Thumbnail {
    /// 縮小の絵を持たない形式。
    Formless,
    /// JPEG で、ファイルに縮小の絵が無い。
    Missing,
    /// ファイルに縮小の絵がある。
    Present,
}

/// 絵の色のコンテキストを決めるもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Contexts {
    /// 色のコンテキストを持たない形式 (BMP と GIF)。
    Formless,
    /// 色のプロファイルを持つ絵。
    Profiled,
    /// まだ一度も答えていない JPEG の絵。
    Fresh,
    /// 他の PNG と JPEG の絵。
    Plain,
}

/// デコーダーと絵の物を番地で引く。
pub trait Decoders {
    /// 番地 `at` のデコーダーが読んだ入れ物の形式の GUID。デコーダーでなければ `None`。
    fn container(&self, at: u32) -> Option<[u8; 16]>;
    /// 番地 `at` の絵の縮小の絵。絵でなければ `None`。
    fn thumbnail(&self, at: u32) -> Option<Thumbnail>;
    /// 番地 `at` のデコーダーの全体のパレット (無い形式と無いファイルは中が `None`)。デコーダーでなければ `None`。
    fn palette(&self, at: u32) -> Option<Option<Palette>>;
    /// 番地 `at` のパレットの中身を入れ替える。パレットでなければ偽。
    fn fill(&mut self, at: u32, palette: Palette) -> bool;
    /// 番地 `at` の絵の色のコンテキスト。絵でなければ `None`。
    fn contexts(&self, at: u32) -> Option<Contexts>;
    /// 番地 `at` の JPEG の絵が色のコンテキストを答えた。
    fn answered_contexts(&mut self, at: u32);
}

/// デコーダーと絵の方法の借りる状態。
pub struct State<'a> {
    /// デコーダーと絵の物。
    pub decoders: &'a mut dyn Decoders,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

impl State<'_> {
    /// `this` のデコーダーの入れ物の形式。
    fn container(&self, this: ComObject) -> Result<[u8; 16], Halt> {
        self.decoders.container(this.0).ok_or_else(foreign)
    }

    /// どの引数にもよらない、デコーダーの断り。
    fn declined(&self, this: ComObject, refusal: Refusal) -> Result<Answer, Halt> {
        self.container(this)?;
        settled(Err(Stop::Refused(refusal)))
    }

    /// 出力先へ NULL を書いて、縮小の絵が無いと答える。
    fn bare(&mut self, thumbnail: Thumbnail, out: WordOut) -> Result<(), Stop> {
        given(out.at().get())?;
        if thumbnail == Thumbnail::Present {
            return Err(Stop::Halted(Halt::Refused(WindowscodecsCase::FileThumbnail.into())));
        }
        pointed(&mut self.guest, out, 0)?;
        Err(Stop::Refused(Refusal::NoThumbnail))
    }

    /// パレットの物 `out` へ全体のパレットを写す。
    fn copied(&mut self, palette: Palette, out: ComObject) -> Result<(), Stop> {
        given(out.0)?;
        if self.decoders.fill(out.0, palette) { Ok(()) } else { Err(Stop::Halted(foreign())) }
    }
}

/// IWICBitmapDecoder::GetContainerFormat。
///
/// # 契約
/// - 拒む: デコーダーでなければ `NotWicObject` で止まる。書けなければ access violation
/// - 後: NULL は E_INVALIDARG。他は入れ物の形式の GUID を書いて S_OK @test(sake::guests wicdecoder::the_default_host_matches_windows) @test(sake_windowscodecs_core::decoder::calls::tests::the_decoder_answers_by_its_container)
pub fn get_container_format(state: State<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    told_guid(state.container(this), state.guest, out)
}

/// IWICBitmapDecoder::GetPreview。
///
/// # 契約
/// - 拒む: デコーダーでなければ `NotWicObject` で止まる
/// - 後: WINCODEC_ERR_UNSUPPORTEDOPERATION @test(sake::guests wicdecoder::the_default_host_matches_windows) @test(sake_windowscodecs_core::decoder::calls::tests::the_decoder_answers_by_its_container)
pub fn get_preview(state: State<'_>, (this, _out): (ComObject, Va)) -> Result<Answer, Halt> {
    state.declined(this, Refusal::UnsupportedOperation)
}

/// IWICBitmapDecoder::GetColorContexts。
///
/// # 契約
/// - 拒む: デコーダーでなければ `NotWicObject` で止まる
/// - 後: WINCODEC_ERR_UNSUPPORTEDOPERATION @test(sake::guests wicdecoder::the_default_host_matches_windows) @test(sake_windowscodecs_core::decoder::calls::tests::the_decoder_answers_by_its_container)
pub fn get_color_contexts(state: State<'_>, (this, ..): (ComObject, DataLength, Va, Va)) -> Result<Answer, Halt> {
    state.declined(this, Refusal::UnsupportedOperation)
}

/// IWICBitmapDecoder::GetThumbnail。
///
/// # 契約
/// - 拒む: デコーダーでなければ `NotWicObject` で止まる
/// - 後: WINCODEC_ERR_CODECNOTHUMBNAIL @test(sake::guests wicdecoder::the_default_host_matches_windows) @test(sake_windowscodecs_core::decoder::calls::tests::the_decoder_answers_by_its_container)
pub fn get_thumbnail(state: State<'_>, (this, _out): (ComObject, Va)) -> Result<Answer, Halt> {
    state.declined(this, Refusal::NoThumbnail)
}

/// IWICBitmapFrameDecode::GetThumbnail。
///
/// # 契約
/// - 拒む: 絵でなければ `NotWicObject` で止まる。縮小の絵のある JPEG は `FileThumbnail` で止まる。書けなければ access violation
/// - 後: JPEG でなければ出力先を見ず WINCODEC_ERR_CODECNOTHUMBNAIL。JPEG は NULL が E_INVALIDARG、他は NULL を書いて WINCODEC_ERR_CODECNOTHUMBNAIL @test(sake::guests wicframe::the_default_host_matches_windows) @test(sake_windowscodecs_core::decoder::calls::tests::only_jpeg_frames_clear_the_thumbnail)
pub fn get_frame_thumbnail(mut state: State<'_>, (this, out): (ComObject, WordOut)) -> Result<Answer, Halt> {
    match state.decoders.thumbnail(this.0).ok_or_else(foreign)? {
        Thumbnail::Formless => settled(Err(Stop::Refused(Refusal::NoThumbnail))),
        thumbnail @ (Thumbnail::Missing | Thumbnail::Present) => settled(state.bare(thumbnail, out)),
    }
}

/// IWICBitmapDecoder::CopyPalette。
///
/// # 契約
/// - 拒む: デコーダーでない物と、写し先がパレットでなければ `NotWicObject` で止まる
/// - 後: 全体のパレットが無ければ写し先を見ず WINCODEC_ERR_PALETTEUNAVAILABLE。写し先の NULL は E_INVALIDARG。他は写して S_OK @test(sake::guests wicdecoder::the_default_host_matches_windows) @test(sake_windowscodecs_core::decoder::calls::tests::only_a_palette_receives_the_whole_palette)
pub fn copy_palette(mut state: State<'_>, (this, out): (ComObject, ComObject)) -> Result<Answer, Halt> {
    match state.decoders.palette(this.0).ok_or_else(foreign)? {
        None => settled(Err(Stop::Refused(Refusal::PaletteUnavailable))),
        Some(palette) => settled(state.copied(palette, out)),
    }
}

/// IWICBitmapFrameDecode::GetColorContexts。
///
/// # 契約
/// - 拒む: 絵でなければ `NotWicObject` で、色のプロファイルを持つ絵は `ColorProfile` で止まる。書けなければ access violation
/// - 後: BMP と GIF は引数を見ずに UNSUPPORTEDOPERATION。PNG と JPEG は数の出力先の NULL が E_INVALIDARG で、他は 0 を書いて S_OK (渡した物は触らない)。JPEG は初めて答えるときに最後のエラーを 0 にする @test(sake::guests wicdecoder::the_default_host_matches_windows) @test(sake::guests wicjpeg::the_default_host_matches_windows) @test(sake_windowscodecs_core::decoder::calls::tests::a_fresh_jpeg_frame_clears_the_error_once)
pub fn get_frame_color_contexts(mut state: State<'_>, (this, _, _, count): (ComObject, DataLength, Va, Va)) -> Result<Answer, Halt> {
    let contexts = state.decoders.contexts(this.0).ok_or_else(foreign)?;
    if contexts == Contexts::Formless {
        return settled(Err(Stop::Refused(Refusal::UnsupportedOperation)));
    }
    let answer = settled((|| {
        given(count.get())?;
        if contexts == Contexts::Profiled {
            return Err(Stop::Halted(Halt::Refused(WindowscodecsCase::ColorProfile.into())));
        }
        if contexts == Contexts::Fresh {
            state.decoders.answered_contexts(this.0);
        }
        Ok(state.guest.write(count, &[0; 4])?)
    })())?;
    let cleared = contexts == Contexts::Fresh && count.get() != 0;
    Ok(if cleared { Answer::fail(WinError::SUCCESS, answer.value) } else { answer })
}
