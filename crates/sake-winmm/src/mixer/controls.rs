//! 線のコントロールと、その値を引いて変える関数。

use sake_num::Table;
use sake::win::args::{Flags, Mixer};
use crate::cases::WinmmCase;
use sake::win::abi::{self, Guest};
use sake::end::End;
use sake::guest::Va;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use kome::ProcessId;
use sake::win::{Env, Reply, state};
use super::super::Winmm;
use super::super::api::{read_words, write_word};
use super::super::volume::{self, Volume};
use super::*;

/// コントロールの今の値。
///
/// # 契約
/// - 後: 音量のコントロールはどの線でもプロセスの音の大きさの左右の大きい方、他は表の値 @test(sake::guests mixer::the_default_host_matches_windows) @test(sake::guests waveinfo::the_default_host_matches_windows)
pub(super) fn value(winmm: &Winmm, control: &Control) -> u32 {
    if control.words[CONTROL_TYPE_AT] == CONTROL_VOLUME { u32::from(winmm.loudness.volume().loudest()) } else { control.value }
}

/// ゲストへ部分ごとに書く。書けなければ `false`。
#[flux_rs::spec(fn(ProcessId, &mut Env, u32, &[(u32, Vec<u8>)]) -> Result<bool, End>)]
pub(super) fn write_parts(process: ProcessId, env: &mut Env<'_>, addr: u32, parts: &[(u32, Vec<u8>)]) -> Result<bool, End> {
    for (offset, data) in parts {
        let Some(at) = Table { base: addr, stride: 1 }.at(*offset) else { return Ok(false) };
        if abi::write_bytes(process, env, Va::new(at), data).or_none()?.is_none() {
            return Ok(false);
        }
    }
    Ok(true)
}

/// MIXERCONTROLDETAILS の頭の語 (cbStruct・cChannels・cMultipleItems・cbDetails) は、全ての声部を一つにした一語の値の形か。
///
/// # 契約
/// - 後: 大きさ 24・声部 1・項目 0・値 4 バイトなら真 @kani(mixer_details_form)
pub(super) const fn single_value([size, channels, multiple, value_size]: [u32; 4]) -> bool {
    size == DETAILS_LEN && channels == 1 && multiple == 0 && value_size == VALUE_LEN
}

/// MIXERLINECONTROLSA の大きさの二語 (cbStruct・cbmxctrl) と旗の形。種類で一つを選ぶなら真、線の全てなら偽。
///
/// # 契約
/// - 拒む: 大きさが 24 と 148 でなければ `UnmeasuredControlsSize`、他の旗は `ControlsOneById`
/// - 後: MIXER_GETLINECONTROLSF_ONEBYTYPE なら真、MIXER_GETLINECONTROLSF_ALL なら偽 @kani(mixer_controls_form)
pub(super) const fn selection([size, control_size]: [u32; 2], flags: u32) -> Result<bool, WinmmCase> {
    if size != LIST_LEN || control_size != CONTROL_LEN {
        return Err(WinmmCase::UnmeasuredControlsSize);
    }
    match flags {
        ALL_CONTROLS => Ok(false),
        BY_CONTROL_TYPE => Ok(true),
        _ => Err(WinmmCase::ControlsOneById),
    }
}

/// # 契約
/// - 拒む: 開いていない HMIXER、番号 (MIXER_GETLINECONTROLSF_ONEBYID) の引き方、読めないか大きさの違う MIXERLINECONTROLSA、無い線、線に無い種類、引いたコントロールの数と違う数、148 でない MIXERCONTROLA の大きさ、書けない入れ物は `Unsupported`
/// - 後: 線の全てのコントロールか、線の初めの、求めた種類のコントロールの MIXERCONTROLA を並べて書いて MMSYSERR_NOERROR。最後のエラーは変えない @test(sake::guests mixer::the_default_host_matches_windows) @test(sake::guests dxsound::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (Mixer, Va, Flags)) -> Result<Reply, End>)]
pub(super) fn mixer_get_line_controls_a(ctx: &mut Ctx<'_, '_, Winmm>, (mixer, addr, flags): (Mixer, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "mixerGetLineControlsA";
    let (winmm, core, env) = ctx.parts();
    opened(winmm, API, mixer.0)?;
    let [size, id, wanted, count, control_size, array] = read_words::<6>(core.process, env, addr.get())?.ok_or(unsupported(API, WinmmCase::UnreadableLineControls))?;
    let by_type = selection([size, control_size], flags.0).map_err(|case| unsupported(API, case))?;
    let line = MIXER_LINES.iter().find(|line| line.words[LINE_ID_AT] == id).ok_or(unsupported(API, WinmmCase::MissingLineControl))?;
    let found = if by_type {
        let at = line.controls.iter().position(|control| control.words[CONTROL_TYPE_AT] == wanted).ok_or(unsupported(API, WinmmCase::MissingLineControl))?;
        line.controls.get(at..at.saturating_add(1)).ok_or(state("ミキサーのコントロールの番号が無い"))?
    } else {
        line.controls
    };
    if usize::try_from(count).ok() != Some(found.len()) {
        return Err(unsupported(API, WinmmCase::ControlCountMismatch));
    }
    for (index, control) in (0u32..).zip(found) {
        let at = Table { base: array, stride: CONTROL_LEN }.at(index).ok_or(unsupported(API, WinmmCase::UnwritableMixerControl))?;
        if !write_parts(core.process, env, at, &control.parts())? {
            return Err(unsupported(API, WinmmCase::UnwritableMixerControl));
        }
    }
    Ok(Reply::Return(MMSYSERR_NOERROR))
}

/// MIXERCONTROLDETAILS (値を一つ、1 チャンネル) を読み、コントロールの番号と値の在りかを返す。
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, (Mixer, Va, Flags)) -> Result<(u32, u32), End>)]
pub(super) fn details(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, (Mixer(mixer), addr, Flags(flags)): (Mixer, Va, Flags)) -> Result<(u32, u32), End> {
    let (winmm, core, env) = ctx.parts();
    speakers(core, api)?;
    if mixer != 0 || flags != 0 {
        opened(winmm, api, mixer)?;
    }
    if flags & !OBJECT_HANDLE != 0 {
        return Err(unsupported(api, WinmmCase::ListTextOrObjectFlags));
    }
    let [size, id, channels, multiple, value_size, values] = read_words::<6>(core.process, env, addr.get())?.ok_or(unsupported(api, WinmmCase::UnreadableControlDetails))?;
    if !single_value([size, channels, multiple, value_size]) {
        return Err(unsupported(api, WinmmCase::UnmeasuredControlDetailsForm));
    }
    Ok((id, values))
}

/// # 契約
/// - 拒む: `details` が拒む形と、書けない値の入れ物は `Unsupported`
/// - 後: コントロールがあればその今の値を書いて MMSYSERR_NOERROR、無ければ MIXERR_INVALCONTROL。最後のエラーは変えない @test(sake::guests mixer::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (Mixer, Va, Flags)) -> Result<Reply, End>)]
pub(super) fn mixer_get_control_details_a(ctx: &mut Ctx<'_, '_, Winmm>, args: (Mixer, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "mixerGetControlDetailsA";
    let (id, values) = details(ctx, API, args)?;
    let (winmm, core, env) = ctx.parts();
    let Some(control) = control(id) else { return Ok(Reply::Return(MIXERR_INVALCONTROL)) };
    if !write_word(core.process, env, values, value(winmm, control))? {
        return Err(unsupported(API, WinmmCase::UnwritableControlDetails));
    }
    Ok(Reply::Return(MMSYSERR_NOERROR))
}

/// # 契約
/// - 拒む: `details` が拒む形、無いか音量でないコントロール、読めない値、ウィンドウへ知らせるミキサーが開いているときの変更は `Unsupported`
/// - 後: 値が Bounds の範囲ならプロセスの音の大きさを左右ともその値にして MMSYSERR_NOERROR (最後のエラーは変えない)。範囲の外なら変えずに MMSYSERR_NOERROR と最後のエラー ERROR_TOO_MANY_POSTS @test(sake::guests mixer::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (Mixer, Va, Flags)) -> Result<Reply, End>)]
pub(super) fn mixer_set_control_details(ctx: &mut Ctx<'_, '_, Winmm>, args: (Mixer, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "mixerSetControlDetails";
    let (id, values) = details(ctx, API, args)?;
    let (_, core, env) = ctx.parts();
    let control = control(id).filter(|control| control.words[CONTROL_TYPE_AT] == CONTROL_VOLUME).ok_or(unsupported(API, WinmmCase::SetMissingOrNonVolume))?;
    let [value] = read_words::<1>(core.process, env, values)?.ok_or(unsupported(API, WinmmCase::UnreadableControlDetailsValue))?;
    let level = u16::try_from(value).ok().filter(|_| (control.bounds[MINIMUM_AT]..=control.bounds[MAXIMUM_AT]).contains(&value));
    let Some(level) = level else {
        ctx.set_last_error(WinError::TOO_MANY_POSTS)?;
        return Ok(Reply::Return(MMSYSERR_NOERROR));
    };
    volume::change(ctx, API, Volume::even(level))?;
    Ok(Reply::Return(MMSYSERR_NOERROR))
}
