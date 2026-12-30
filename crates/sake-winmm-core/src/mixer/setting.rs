//! mixerSetControlDetails: 値を読み、プロセスの音の大きさを変えてホストへ渡す。

use sake_winapi::args::{Flags, Mixer};
use sake_winapi::error::WinError;
use sake_winapi::guest::Guest;
use sake_winapi::portable::MixerDetailsAt;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{MMSYSERR_NOERROR, MixerCase, Mixers, Mixing, mixer_set_control_details};
use crate::volume::{Louder, Loudness, Volume};

/// mixerSetControlDetails の借りる状態。
pub struct Adjusting<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// ミキサーの状態。
    pub mixers: &'a mut Mixers,
    /// 仮想の音の装置があるか。
    pub speakers: bool,
    /// プロセスの音の大きさ。
    pub loudness: &'a mut Loudness,
    /// 値の変わったことをウィンドウへ知らせるミキサーが開いているか。
    pub notifies: bool,
}

/// mixerSetControlDetails。
///
/// # 契約
/// - 拒む: [`mixer_set_control_details`] の拒むもの、ウィンドウへ知らせるミキサーが開いているときの変更
/// - 後: 値が範囲の中ならプロセスの音の大きさを左右ともその値にし、変われば [`Louder`] を頼んで MMSYSERR_NOERROR (最後のエラーは変えない)。範囲の外なら変えずに MMSYSERR_NOERROR と最後のエラー ERROR_TOO_MANY_POSTS @test(prop_volume_controls_tell_the_loudest) @test(sake::guests mixer::the_default_host_matches_windows)
pub struct SetControlDetails;

impl Operation for SetControlDetails {
    type Args = (Mixer, MixerDetailsAt, Flags);
    type State<'a> = Adjusting<'a>;
    type Ask = Louder;
    type Next = Answer;

    fn start(state: Adjusting<'_>, args: (Mixer, MixerDetailsAt, Flags)) -> Result<Step<Louder, Answer>, Halt> {
        let loudest = state.loudness.volume().loudest();
        let mixing = Mixing { guest: state.guest, mixers: state.mixers, speakers: state.speakers, loudest };
        let Some(level) = mixer_set_control_details(mixing, args)? else {
            return Ok(Step::Done(Answer::fail(WinError::TOO_MANY_POSTS, MMSYSERR_NOERROR)));
        };
        if state.notifies {
            return Err(Halt::Refused(MixerCase::MixerNotice.into()));
        }
        let answer = Answer::new(MMSYSERR_NOERROR);
        Ok(match state.loudness.change(Volume::even(level)) {
            Some(louder) => Step::Ask(louder, answer),
            None => Step::Done(answer),
        })
    }

    fn resume(_: Adjusting<'_>, answer: Answer, (): ()) -> Result<Step<Louder, Answer>, Halt> {
        Ok(Step::Done(answer))
    }
}
