//! 読んだファイルの形式だけで答える、デコーダーと絵の方法。

use sake_winapi::args::{ComObject, DataLength};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::answering::{Stop, foreign, given, put, settled};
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

/// デコーダーと絵の物を番地で引く。
pub trait Decoders {
    /// 番地 `at` のデコーダーが読んだ入れ物の形式の GUID。デコーダーでなければ `None`。
    fn container(&self, at: u32) -> Option<[u8; 16]>;
    /// 番地 `at` の絵の縮小の絵。絵でなければ `None`。
    fn thumbnail(&self, at: u32) -> Option<Thumbnail>;
}

/// デコーダーと絵の方法の借りる状態。
pub struct State<'a> {
    /// デコーダーと絵の物。
    pub decoders: &'a dyn Decoders,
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
    fn bare(&mut self, thumbnail: Thumbnail, out: Va) -> Result<(), Stop> {
        given(out.get())?;
        if thumbnail == Thumbnail::Present {
            return Err(Stop::Halted(Halt::Refused(WindowscodecsCase::FileThumbnail.into())));
        }
        self.guest.write(out, &[0; 4])?;
        Err(Stop::Refused(Refusal::NoThumbnail))
    }
}

/// IWICBitmapDecoder::GetContainerFormat。
///
/// # 契約
/// - 拒む: デコーダーでなければ `NotWicObject` で止まる。書けなければ access violation
/// - 後: NULL は E_INVALIDARG。他は入れ物の形式の GUID を書いて S_OK @test(sake::guests wicdecoder::the_default_host_matches_windows) @test(sake_windowscodecs_core::decoder::calls::tests::the_decoder_answers_by_its_container)
pub fn get_container_format(mut state: State<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let container = state.container(this)?;
    settled(put(&mut state.guest, out, &container))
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
pub fn get_frame_thumbnail(mut state: State<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    match state.decoders.thumbnail(this.0).ok_or_else(foreign)? {
        Thumbnail::Formless => settled(Err(Stop::Refused(Refusal::NoThumbnail))),
        thumbnail @ (Thumbnail::Missing | Thumbnail::Present) => settled(state.bare(thumbnail, out)),
    }
}
