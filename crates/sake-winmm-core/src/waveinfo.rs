//! waveOut の装置の説明・音量・番号・メッセージ (`waveOutGetDevCapsA/W`・`waveOutGetVolume`・`waveOutSetVolume`・`waveOutGetID`・
//! `waveOutMessage`)。
//!
//! 装置は番号 0 の仮想の装置と WAVE_MAPPER で、説明は CI の Windows の仮想の音声装置 (Scream) と同じ。装置の引数には、
//! 開いている HWAVEOUT も渡せる (guest/waveinfo.golden、規則は docs/measured/winmm.md)。

use sake_winapi::args::{Number, WaveOut};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, Operation, Step, refuse_fault};

pub use self::capabilities::{wave_out_get_dev_caps_a, wave_out_get_dev_caps_w};
pub use self::messages::wave_out_message;
use crate::volume::{Louder, Loudness, Volume};
use crate::wave::open::Route;

pub(crate) mod capabilities;
mod messages;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

sake_core::cases! {
    /// waveOut の装置の関数の、扱わない使い方。
    WaveInfoCase {
        LongWaveCaps = "WAVEOUTCAPS より大きい大きさの waveOutGetDevCaps",
        MixerNotice = "値の変わったことをウィンドウへ知らせるミキサーの、値の変更",
        UnmeasuredWaveMessage = "測っていない waveOutMessage のメッセージ",
        UnwritableWaveAnswer = "書けない音量・番号の出力先",
        UnwritableWaveCaps = "書けない WAVEOUTCAPS",
    }
}

/// MMSYSERR_*。
const MMSYSERR_NOERROR: u32 = 0;
const MMSYSERR_BADDEVICEID: u32 = 2;
const MMSYSERR_INVALHANDLE: u32 = 5;
const MMSYSERR_NODRIVER: u32 = 6;
const MMSYSERR_NOTSUPPORTED: u32 = 8;
const MMSYSERR_INVALPARAM: u32 = 11;

/// HWAVEOUT の表の一つの装置。
pub trait Opening {
    /// 開いている (閉じていない) 装置の、開いたときの先。
    fn route(&self) -> Option<Route>;
}

/// waveOut の装置の関数の借りる状態。
pub struct Waving<'a, W> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// HWAVEOUT から装置へ。
    pub waves: &'a sake_ordered::BTreeMap<u32, W>,
    /// 仮想の音の装置があるか。
    pub speakers: bool,
    /// プロセスの音の大きさ。
    pub loudness: &'a mut Loudness,
    /// 値の変わったことをウィンドウへ知らせるミキサーが開いているか。
    pub notifies: bool,
}

/// 装置の引数の指すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Named {
    /// 先の番号。
    Route(Route),
    /// 開いている HWAVEOUT と、開いたときの先。
    Handle(Route),
}

impl Named {
    /// 指すものの先。
    ///
    /// # 契約
    /// - 後: 番号の先か、HWAVEOUT を開いたときの先 @test(sake::guests waveinfo::the_default_host_matches_windows)
    const fn route(self) -> Route {
        match self {
            Named::Route(route) | Named::Handle(route) => route,
        }
    }
}

impl<W: Opening> Waving<'_, W> {
    /// 装置の引数の指すもの。
    ///
    /// # 契約
    /// - 拒む: 音の装置が無いか、先の番号でも開いている HWAVEOUT でもなければ `None`
    /// - 後: 先の番号ならその先、開いている HWAVEOUT ならそれ @test(prop_ids_and_handles_name_devices) @test(sake::guests waveinfo::the_default_host_matches_windows)
    fn named(&self, word: u32) -> Option<Named> {
        if !self.speakers {
            return None;
        }
        match Route::of(word) {
            Some(route) => Some(Named::Route(route)),
            None => self.waves.get(&word).and_then(Opening::route).map(Named::Handle),
        }
    }

    /// 開いている装置があるか。
    fn any_open(&self) -> bool {
        self.waves.values().any(|wave| wave.route().is_some())
    }

    /// 出力先 `out` へ `value` を書いて成功を返す。
    fn tell(&mut self, out: Va, value: u32) -> Result<Answer, Halt> {
        refuse_fault(self.guest.write(out, &value.to_le_bytes()), WaveInfoCase::UnwritableWaveAnswer)?;
        Ok(Answer::new(MMSYSERR_NOERROR))
    }

    /// 今の音量を `out` へ書く。
    ///
    /// # 契約
    /// - 後: 音量の語を書いて MMSYSERR_NOERROR、最後のエラーは [`Loudness::succeeded`] @test(prop_volume_is_read_back) @test(sake::guests waveinfo::the_default_host_matches_windows)
    fn tell_volume(&mut self, out: Va) -> Result<Answer, Halt> {
        let volume = self.loudness.volume().word();
        let answer = self.tell(out, volume)?;
        let open = self.any_open();
        let error = self.loudness.succeeded(open);
        Ok(Answer { error, ..answer })
    }
}

/// waveOutGetID。
///
/// # 契約
/// - 後: 開いている HWAVEOUT なら、開いたときの番号 (0 か WAVE_MAPPER) を書いて MMSYSERR_NOERROR。NULL の出力先は MMSYSERR_INVALPARAM、他は MMSYSERR_INVALHANDLE。最後のエラーは変えない @test(prop_ids_and_handles_name_devices) @test(sake::guests waveinfo::the_default_host_matches_windows)
///
/// # Errors
///
/// 出力先に書けなければ拒む。
pub fn wave_out_get_id<W: Opening>(mut view: Waving<'_, W>, (wave, out): (WaveOut, Va)) -> Result<Answer, Halt> {
    if out.get() == 0 {
        return Ok(Answer::new(MMSYSERR_INVALPARAM));
    }
    match view.named(wave.0) {
        Some(Named::Handle(route)) => view.tell(out, route.id()),
        Some(Named::Route(_)) | None => Ok(Answer::new(MMSYSERR_INVALHANDLE)),
    }
}

/// waveOutGetVolume。
///
/// # 契約
/// - 後: NULL の出力先は MMSYSERR_INVALPARAM、無い装置は MMSYSERR_BADDEVICEID (どちらも最後のエラーを変えない)。他は今の音量 @test(prop_volume_is_read_back) @test(sake::guests waveinfo::the_default_host_matches_windows)
///
/// # Errors
///
/// 出力先に書けなければ拒む。
pub fn wave_out_get_volume<W: Opening>(mut view: Waving<'_, W>, (wave, out): (WaveOut, Va)) -> Result<Answer, Halt> {
    if out.get() == 0 {
        return Ok(Answer::new(MMSYSERR_INVALPARAM));
    }
    if view.named(wave.0).is_none() {
        return Ok(Answer::new(MMSYSERR_BADDEVICEID));
    }
    view.tell_volume(out)
}

/// waveOutSetVolume。
///
/// # 契約
/// - 拒む: 値の変わったことをウィンドウへ知らせるミキサーが開いているとき
/// - 後: 無い装置は MMSYSERR_BADDEVICEID (最後のエラーは変えない)。他はどの装置や HWAVEOUT でもプロセスに一つの音量を変え、変われば [`Louder`] を頼んで MMSYSERR_NOERROR。最後のエラーは [`Loudness::succeeded`] @test(prop_volume_is_read_back) @test(sake::guests waveinfo::the_default_host_matches_windows)
pub struct SetVolume<W>(core::marker::PhantomData<W>);

impl<W: Opening + 'static> Operation for SetVolume<W> {
    type Args = (WaveOut, Number);
    type State<'a> = Waving<'a, W>;
    type Ask = Louder;
    type Next = Answer;

    fn start(view: Waving<'_, W>, (wave, level): (WaveOut, Number)) -> Result<Step<Louder, Answer>, Halt> {
        if view.named(wave.0).is_none() {
            return Ok(Step::Done(Answer::new(MMSYSERR_BADDEVICEID)));
        }
        if view.notifies {
            return Err(Halt::Refused(WaveInfoCase::MixerNotice.into()));
        }
        let open = view.any_open();
        let told = view.loudness.change(Volume::of(level.0));
        let answer = Answer { error: view.loudness.succeeded(open), ..Answer::new(MMSYSERR_NOERROR) };
        Ok(match told {
            Some(louder) => Step::Ask(louder, answer),
            None => Step::Done(answer),
        })
    }

    fn resume(_: Waving<'_, W>, answer: Answer, (): ()) -> Result<Step<Louder, Answer>, Halt> {
        Ok(Step::Done(answer))
    }
}
