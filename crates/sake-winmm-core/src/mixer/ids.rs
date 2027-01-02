//! mixerGetID: 物の種類と値から、そのミキサーの装置の番号を答える (guest/mixerw.golden)。

use sake_ordered::BTreeMap;
use sake_winapi::args::{Flags, Mixer};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, refuse_fault};

use super::{MMSYSERR_BADDEVICEID, MMSYSERR_INVALHANDLE, MMSYSERR_NOERROR, MixerCase, Mixers, refused};
use crate::midi;
use crate::waveinfo::Opening;

/// MMSYSERR_NODRIVER・INVALFLAG・INVALPARAM。
const NODRIVER: u32 = 6;
const INVALFLAG: u32 = 10;
const INVALPARAM: u32 = 11;
/// 旗の、物の種類の欄。他のビットは受けない。
const KIND: u32 = 0xF000_0000;
/// 装置の番号 -1 (WAVE_MAPPER と MIDI_MAPPER)。
const MAPPER: u32 = 0xFFFF_FFFF;

/// mixerGetID の借りる状態。
pub struct Identity<'a, W> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// ミキサーの状態。
    pub mixers: &'a Mixers,
    /// 開いた waveOut の装置。
    pub waves: &'a BTreeMap<u32, W>,
    /// midiOut の状態。
    pub midi: &'a midi::Ports,
    /// 仮想の音の装置があるか。
    pub speakers: bool,
}

/// 物の答え: 装置の番号か、失敗の番号。
type Found = Result<u32, (u32, Option<WinError>)>;

/// 種類 `kind` の値 `object` のミキサーの装置の番号。機械の装置は、waveOut と midiOut とミキサーが一つずつで、録音と MIDI の入力は無い。
fn found<W: Opening>(state: &Identity<'_, W>, kind: u32, object: u32) -> Found {
    let mixer = state.mixers.open.contains_key(&object);
    let wave = state.waves.get(&object).and_then(Opening::route);
    let synth = state.midi.port(object);
    let bad = Err((MMSYSERR_BADDEVICEID, None));
    let nodriver = Err((NODRIVER, None));
    match kind {
        // MIXER_OBJECTF_MIXER: 装置の番号か HMIXER。
        // HMIXER (種類 8) も番号 0 とハンドルを受ける。
        0x0 | 0x8 if object == 0 || mixer => Ok(0),
        // WAVEOUT と MIDIOUT の装置の番号。
        0x1 | 0x3 if object == 0 => Ok(0),
        // WAVEOUT の番号 -1 は最後のエラーも変える。waveOut を開いていれば ERROR_SXS_KEY_NOT_FOUND、いなければ 0。
        0x1 if object == MAPPER => {
            let open = state.waves.values().any(|wave| wave.route().is_some());
            Err((NODRIVER, Some(if open { WinError::SXS_KEY_NOT_FOUND } else { WinError::SUCCESS })))
        }
        0x2 | 0x3 if object == MAPPER => nodriver,
        0x0..=0x3 | 0x5 => bad,
        // HWAVEOUT と HMIDIOUT。WAVE_MAPPER で開いた waveOut は装置 0 のミキサー、MIDI_MAPPER で開いた midiOut にはミキサーが無い。
        0x9 => wave.map(|route| if route.id() == MAPPER { 0 } else { route.id() }).ok_or((MMSYSERR_INVALHANDLE, None)),
        0xB => match synth.map(|port| port.route.id()) {
            Some(MAPPER) => nodriver,
            Some(id) => Ok(id),
            None => Err((MMSYSERR_INVALHANDLE, None)),
        },
        0x8 | 0xA => Err((MMSYSERR_INVALHANDLE, None)),
        _ => Err((INVALPARAM, None)),
    }
}

/// `mixerGetID(物, 番号の出力先, 旗)`。
///
/// # 契約
/// - 拒む: 音の装置の無い機械、書けない出力先
/// - 後: 種類の欄の他のビットは MMSYSERR_INVALFLAG、NULL の出力先は MMSYSERR_INVALPARAM (どちらも何も書かない)。他は種類ごとに装置の番号を書いて MMSYSERR_NOERROR、失敗なら -1 を書いてその番号 @test(prop_an_object_names_the_mixer) @test(sake::guests mixerw::the_default_host_matches_windows)
///
/// # Errors
///
/// 拒むものは [`Halt::Refused`]。
pub fn mixer_get_id<W: Opening>(mut state: Identity<'_, W>, (Mixer(object), out, Flags(flags)): (Mixer, Va, Flags)) -> Result<Answer, Halt> {
    if !state.speakers {
        return Err(refused(MixerCase::MixerWithoutDevice));
    }
    if flags & !KIND != 0 {
        return Ok(Answer::new(INVALFLAG));
    }
    if out.get() == 0 {
        return Ok(Answer::new(INVALPARAM));
    }
    let [.., kind] = flags.to_le_bytes();
    let (id, answer) = match found(&state, u32::from(kind >> 4), object) {
        Ok(id) => (id, Answer::new(MMSYSERR_NOERROR)),
        Err((code, None)) => (u32::MAX, Answer::new(code)),
        Err((code, Some(error))) => (u32::MAX, Answer::fail(error, code)),
    };
    refuse_fault(state.guest.write_words(out, &[id]), MixerCase::UnwritableMixerId)?;
    Ok(answer)
}
