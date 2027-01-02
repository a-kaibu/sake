//! 録音の関数の殻。確かめと答えは `sake_winmm_core::record`。

use core::fmt::Debug;

use sake::end::End;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_save::Save;
use sake_winmm_core::devices::midi_in_get_num_devs;
use sake_winmm_core::record::caps::{midi_in_get_dev_caps, wave_in_get_dev_caps_a, wave_in_get_dev_caps_w};
use sake_winmm_core::record::handle::{closed_input, input_message, midi_in_get_id, wave_in_get_id, wave_in_get_position};
use sake_winmm_core::record::header::{
    midi_in_add_buffer, midi_in_prepare_header, midi_in_unprepare_header, wave_in_add_buffer, wave_in_prepare_header, wave_in_unprepare_header,
};
use sake_winmm_core::record::open::{Asked, MidiInOpen, WaveInOpen};

use super::views::{guest, stateless};
use super::{Winmm, needs};

/// 実装している winmm の関数。
pub static APIS: [Api; 26] = [
    api!(Winmm, "waveInGetDevCapsA", narrow pure(guest) wave_in_get_dev_caps_a),
    api!(Winmm, "waveInGetDevCapsW", narrow pure(guest) wave_in_get_dev_caps_w),
    api!(Winmm, "waveInOpen", narrow step(guest) WaveInOpen),
    api!(Winmm, "waveInClose", narrow pure(stateless) closed_input),
    api!(Winmm, "waveInPrepareHeader", narrow pure(guest) wave_in_prepare_header),
    api!(Winmm, "waveInUnprepareHeader", narrow pure(guest) wave_in_unprepare_header),
    api!(Winmm, "waveInAddBuffer", narrow pure(guest) wave_in_add_buffer),
    api!(Winmm, "waveInStart", narrow pure(stateless) closed_input),
    api!(Winmm, "waveInStop", narrow pure(stateless) closed_input),
    api!(Winmm, "waveInReset", narrow pure(stateless) closed_input),
    api!(Winmm, "waveInMessage", narrow pure(stateless) input_message),
    api!(Winmm, "waveInGetPosition", narrow pure(stateless) wave_in_get_position),
    api!(Winmm, "waveInGetID", narrow pure(stateless) wave_in_get_id),
    api!(Winmm, "midiInGetNumDevs", narrow pure(stateless) midi_in_get_num_devs),
    api!(Winmm, "midiInGetDevCapsA", narrow pure(guest) midi_in_get_dev_caps),
    api!(Winmm, "midiInGetDevCapsW", narrow pure(guest) midi_in_get_dev_caps),
    api!(Winmm, "midiInOpen", narrow step(guest) MidiInOpen),
    api!(Winmm, "midiInClose", narrow pure(stateless) closed_input),
    api!(Winmm, "midiInPrepareHeader", narrow pure(guest) midi_in_prepare_header),
    api!(Winmm, "midiInUnprepareHeader", narrow pure(guest) midi_in_unprepare_header),
    api!(Winmm, "midiInAddBuffer", narrow pure(guest) midi_in_add_buffer),
    api!(Winmm, "midiInStart", narrow pure(stateless) closed_input),
    api!(Winmm, "midiInStop", narrow pure(stateless) closed_input),
    api!(Winmm, "midiInReset", narrow pure(stateless) closed_input),
    api!(Winmm, "midiInMessage", narrow pure(stateless) input_message),
    api!(Winmm, "midiInGetID", narrow pure(stateless) midi_in_get_id),
];

impl Carry<Winmm> for Asked {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Winmm>, keep: Keep<N>) -> Result<Carried<bool, N>, End> {
        let Asked::Window(hwnd) = self;
        Ok(Carried::Now(needs::window_exists(ctx, hwnd), keep))
    }

    fn received(_: Arrived<'_>) -> Result<bool, End> {
        Err(End::Broken(sake::end::Broken::State("録音の装置を開く処理はコールバックを呼ばない")))
    }
}
