//! mixerGetLineInfoA と W: 引き方で表の線を探し、幅と文字の形の MIXERLINE を書く。

use sake_winapi::args::{Flags, Mixer};
use sake_winapi::encoding::Encoding;
use sake_winapi::error::WinError;
use sake_winapi::portable::MixerLineAt;
use sake_winapi::step::{Answer, Halt};

use super::table::{DESTINATION_AT, LINE_ID_AT, Line, MIXER_LINES, SOURCE_AT, is_source};
use super::{BY_DESTINATION, BY_LINE_ID, BY_SOURCE, MIXERR_INVALLINE, MMSYSERR_NOERROR, MixerCase, Mixing, layout, refused};

/// 引き方と引く線の欄。
type Query = (Mixer, MixerLineAt, Flags);

/// 引いた線の MIXERLINE を書く。線が無ければ MIXERR_INVALLINE。
fn line_info(view: &mut Mixing<'_>, chars: Encoding, (mixer, addr, flags): Query) -> Result<Option<&'static Line>, Halt> {
    view.opened(mixer.0)?;
    let width = addr.width();
    let addr = addr.at();
    let [size, destination, source, id] = view.words::<4>(addr.get(), MixerCase::UnreadableMixerLine)?;
    if size != layout::sizes(width).line_of(chars) {
        return Err(refused(MixerCase::UnmeasuredMixerLineSize));
    }
    let found = match flags.0 {
        BY_DESTINATION => MIXER_LINES.iter().find(|line| !is_source(line) && line.words[DESTINATION_AT] == destination),
        BY_SOURCE => {
            if !MIXER_LINES.iter().any(|line| !is_source(line) && line.words[DESTINATION_AT] == destination) {
                return Err(refused(MixerCase::MissingDestinationSource));
            }
            MIXER_LINES.iter().find(|line| is_source(line) && line.words[DESTINATION_AT] == destination && line.words[SOURCE_AT] == source)
        }
        BY_LINE_ID => MIXER_LINES.iter().find(|line| line.words[LINE_ID_AT] == id),
        _ => return Err(refused(MixerCase::UnmeasuredLineInfoQuery)),
    };
    let Some(line) = found else { return Ok(None) };
    view.write_parts(addr.get(), &line.parts(width, chars), MixerCase::UnwritableMixerLine)?;
    Ok(Some(line))
}

/// mixerGetLineInfoA。
///
/// # 契約
/// - 拒む: 開いていない HMIXER、読めないか大きさが幅の MIXERLINEA (32 ビットで 168、x64 で 172) と違う MIXERLINEA、無い行き先の源、測っていない引き方、書けない入れ物
/// - 後: 引き方 (行き先・源・線の番号) で表の線を探し、あればその MIXERLINEA を書いて MMSYSERR_NOERROR (行き先の線なら最後のエラーを ERROR_INVALID_PARAMETER にする)、無ければ MIXERR_INVALLINE (最後のエラーは変えない) @test(sake::guests mixer::the_default_host_matches_windows)
///
/// # Errors
///
/// 拒むものは [`Halt::Refused`]。
pub fn mixer_get_line_info_a(mut view: Mixing<'_>, query: Query) -> Result<Answer, Halt> {
    let Some(line) = line_info(&mut view, Encoding::Ansi, query)? else { return Ok(Answer::new(MIXERR_INVALLINE)) };
    if is_source(line) {
        return Ok(Answer::new(MMSYSERR_NOERROR));
    }
    Ok(Answer::fail(WinError::INVALID_PARAMETER, MMSYSERR_NOERROR))
}

/// mixerGetLineInfoW。
///
/// # 契約
/// - 拒む: [`mixer_get_line_info_a`] の拒むもの (MIXERLINEW の大きさは 32 ビットで 280、x64 で 284)
/// - 後: 線があればその MIXERLINEW を書いて (名前の後ろは 0) MMSYSERR_NOERROR、無ければ MIXERR_INVALLINE。最後のエラーは変えない @test(sake::guests mixerw::the_default_host_matches_windows)
///
/// # Errors
///
/// 拒むものは [`Halt::Refused`]。
pub fn mixer_get_line_info_w(mut view: Mixing<'_>, query: Query) -> Result<Answer, Halt> {
    let found = line_info(&mut view, Encoding::Wide, query)?;
    Ok(Answer::new(if found.is_some() { MMSYSERR_NOERROR } else { MIXERR_INVALLINE }))
}
