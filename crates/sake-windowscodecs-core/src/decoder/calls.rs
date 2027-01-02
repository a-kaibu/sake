//! 読んだファイルで答える、デコーダーと絵の方法。

use sake_image::{Color, Palette, Profiles};
use sake_winapi::portable::WordOut;
use sake_winapi::args::{ComObject, DataLength};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::answering::{Stop, foreign, given, settled, told_guid};
use crate::cases::WindowscodecsCase;
use crate::color::ColorContext;
use crate::guestly::pointer_at;
use crate::refusal::{Refusal, faulted};

#[cfg(test)]
mod tests;

/// 絵の色のコンテキストを決めるもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Contexts {
    /// 色のコンテキストを持たない形式 (BMP と GIF)。
    Formless,
    /// PNG と JPEG の絵。
    Listed {
        /// 持つ色のコンテキスト。
        profiles: Profiles,
        /// まだ一度も答えていない JPEG の絵。
        fresh: bool,
    },
}

/// 番地の物はデコーダーでない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotDecoder;

/// デコーダーと絵の物を番地で引く。
pub trait Decoders {
    /// 番地 `at` のデコーダーが読んだ入れ物の形式の GUID。デコーダーでなければ `None`。
    fn container(&self, at: u32) -> Option<[u8; 16]>;
    /// 番地 `at` のデコーダーの全体のパレット (無い形式と無いファイルは `None`)。
    ///
    /// # Errors
    /// デコーダーでなければ [`NotDecoder`]。
    fn palette(&self, at: u32) -> Result<Option<Palette>, NotDecoder>;
    /// 番地 `at` のパレットの中身を入れ替える。パレットでなければ偽。
    fn fill(&mut self, at: u32, palette: Palette) -> bool;
    /// 番地 `at` の絵の色のコンテキスト。絵でなければ `None`。
    fn contexts(&self, at: u32) -> Option<Contexts>;
    /// 番地 `at` の JPEG の絵が色のコンテキストを答えた。
    fn answered_contexts(&mut self, at: u32);
    /// 番地 `at` の絵の持つ色を並び順に。絵でなければ `None`。
    fn colors(&self, at: u32) -> Option<Vec<Color>>;
    /// 番地 `at` の色のコンテキスト。色のコンテキストでなければ `None`。
    fn color_mut(&mut self, at: u32) -> Option<&mut ColorContext>;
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

/// IWICBitmapDecoder::CopyPalette。
///
/// # 契約
/// - 拒む: デコーダーでない物と、写し先がパレットでなければ `NotWicObject` で止まる
/// - 後: 全体のパレットが無ければ写し先を見ず WINCODEC_ERR_PALETTEUNAVAILABLE。写し先の NULL は E_INVALIDARG。他は写して S_OK @test(sake::guests wicdecoder::the_default_host_matches_windows) @test(sake_windowscodecs_core::decoder::calls::tests::only_a_palette_receives_the_whole_palette)
pub fn copy_palette(mut state: State<'_>, (this, out): (ComObject, ComObject)) -> Result<Answer, Halt> {
    match state.decoders.palette(this.0).map_err(|NotDecoder| foreign())? {
        None => settled(Err(Stop::Refused(Refusal::PaletteUnavailable))),
        Some(palette) => settled(state.copied(palette, out)),
    }
}

/// 絵の色を、ゲストの並び `contexts` の先頭から `room` 個の色のコンテキストへ入れる。
fn handed(state: &mut State<'_>, this: u32, room: u32, contexts: WordOut) -> Result<(), Stop> {
    let colors = state.decoders.colors(this).ok_or_else(foreign)?;
    for (index, color) in (0..room).zip(colors) {
        let at = pointer_at(&mut state.guest, contexts.element(index))?;
        given(at)?;
        let held = state.decoders.color_mut(at).ok_or_else(foreign)?;
        match color {
            Color::Profile(profile) => held.load(profile.into())?,
            Color::Exif(space) => held.name(space)?,
            Color::Unheld => return Err(Stop::Halted(Halt::Refused(WindowscodecsCase::ColorProfile.into()))),
        }
    }
    Ok(())
}

/// IWICBitmapFrameDecode::GetColorContexts。
///
/// # 契約
/// - 拒む: 絵と、渡した物が色のコンテキストでなければ `NotWicObject` で、中身を持たない色の受け取りは `ColorProfile` で、測っていない Exif は `UnmeasuredFile` で止まる。読み書きできなければ access violation
/// - 後: BMP と GIF は引数を見ずに UNSUPPORTEDOPERATION。PNG と JPEG は数の出力先の NULL が E_INVALIDARG で、他は持つ数 (並びに入れるときは受け取る数まで) を書き、渡した並びがあれば先頭から色を入れる (並びの NULL の物は E_INVALIDARG、種類の違う物は WINCODEC_ERR_WRONGSTATE)。Exif の読めない JPEG は 0 を書いて読み手の答え。JPEG は初めて答えるときに最後のエラーを 0 にする @test(sake::guests wicdecoder::the_default_host_matches_windows) @test(sake::guests wicjpeg::the_default_host_matches_windows) @test(sake_windowscodecs_core::decoder::calls::tests::a_fresh_jpeg_frame_clears_the_error_once) @test(sake::guests wiccc::the_default_host_matches_windows)
pub fn get_frame_color_contexts(mut state: State<'_>, (this, room, contexts, count): (ComObject, DataLength, WordOut, Va)) -> Result<Answer, Halt> {
    let Contexts::Listed { profiles, fresh } = state.decoders.contexts(this.0).ok_or_else(foreign)? else {
        return settled(Err(Stop::Refused(Refusal::UnsupportedOperation)));
    };
    let answer = settled((|| {
        given(count.get())?;
        let (listed, fault) = match profiles {
            Profiles::Listed(listed) => (listed, None),
            Profiles::Broken(fault) => (0, Some(fault)),
            Profiles::Unmeasured => return Err(Stop::Halted(Halt::Refused(WindowscodecsCase::UnmeasuredFile.into()))),
        };
        if fresh {
            state.decoders.answered_contexts(this.0);
        }
        let filled = contexts.at().get() != 0 && room.0 != 0;
        // 並びに入れるときは、入れた数。
        let told = if filled { listed.min(room.0) } else { listed };
        state.guest.write(count, &told.to_le_bytes())?;
        match fault {
            Some(fault) => Err(Stop::Refused(faulted(fault))),
            None if filled => handed(&mut state, this.0, room.0, contexts),
            None => Ok(()),
        }
    })())?;
    let cleared = fresh && count.get() != 0;
    Ok(if cleared { Answer::fail(WinError::SUCCESS, answer.value) } else { answer })
}
