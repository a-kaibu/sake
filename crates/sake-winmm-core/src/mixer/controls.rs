//! 線のコントロールと、その値を引いて変える関数。

use sake_num::Table;
use sake_winapi::args::{Flags, Mixer};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::portable::{MixerControlsAt, MixerDetailsAt};

use super::table::{CONTROL_TYPE_AT, Control, LINE_ID_AT, MAXIMUM_AT, MINIMUM_AT, MIXER_LINES, control};
use super::{MixerCase, Mixing, layout, refused};
use super::{ALL_CONTROLS, BY_CONTROL_TYPE, CONTROL_LEN, CONTROL_VOLUME, MIXERR_INVALCONTROL, MMSYSERR_NOERROR, OBJECT_HANDLE, VALUE_LEN};

/// コントロールの今の値: 音量のコントロールはどの線でもプロセスの音の大きさ、他は表の値。
fn value(loudest: u16, control: &Control) -> u32 {
    if control.words[CONTROL_TYPE_AT] == CONTROL_VOLUME { u32::from(loudest) } else { control.value }
}

/// MIXERCONTROLDETAILS の頭の語 (cbStruct・cChannels・cMultipleItems・cbDetails) は、全ての声部を一つにした一語の値の形か。
///
/// # 契約
/// - 後: 大きさ `len`・声部 1・項目 0・値 4 バイトなら真 @kani(mixer_details_form)
pub(super) const fn single_value(len: u32, [size, channels, multiple, value_size]: [u32; 4]) -> bool {
    size == len && channels == 1 && multiple == 0 && value_size == VALUE_LEN
}

/// MIXERLINECONTROLSA の大きさの二語 (cbStruct・cbmxctrl) と旗の形。種類で一つを選ぶなら真、線の全てなら偽。
///
/// # 契約
/// - 拒む: 大きさが `len` と 148 でなければ `UnmeasuredControlsSize`、他の旗は `ControlsOneById`
/// - 後: MIXER_GETLINECONTROLSF_ONEBYTYPE なら真、MIXER_GETLINECONTROLSF_ALL なら偽 @kani(mixer_controls_form)
pub(super) const fn selection(len: u32, [size, control_size]: [u32; 2], flags: u32) -> Result<bool, MixerCase> {
    if size != len || control_size != CONTROL_LEN {
        return Err(MixerCase::UnmeasuredControlsSize);
    }
    match flags {
        ALL_CONTROLS => Ok(false),
        BY_CONTROL_TYPE => Ok(true),
        _ => Err(MixerCase::ControlsOneById),
    }
}

/// mixerGetLineControlsA。
///
/// # 契約
/// - 拒む: 開いていない HMIXER、番号 (MIXER_GETLINECONTROLSF_ONEBYID) の引き方、読めないか大きさの違う MIXERLINECONTROLSA、無い線、線に無い種類、引いたコントロールの数と違う数、148 でない MIXERCONTROLA の大きさ、書けない入れ物
/// - 後: 線の全てのコントロールか、線の初めの、求めた種類のコントロールの MIXERCONTROLA を並べて書いて MMSYSERR_NOERROR。最後のエラーは変えない @test(sake::guests mixer::the_default_host_matches_windows) @test(sake::guests dxsound::the_default_host_matches_windows)
///
/// # Errors
///
/// 拒むものは [`Halt::Refused`]。
pub fn mixer_get_line_controls_a(mut view: Mixing<'_>, (mixer, addr, flags): (Mixer, MixerControlsAt, Flags)) -> Result<Answer, Halt> {
    view.opened(mixer.0)?;
    let layout::Listing { size, id, wanted, count, control_size, array } = view.listing(addr)?;
    let by_type = selection(layout::sizes(addr.width()).controls, [size, control_size], flags.0).map_err(refused)?;
    let line = MIXER_LINES.iter().find(|line| line.words[LINE_ID_AT] == id).ok_or(refused(MixerCase::MissingLineControl))?;
    let found = if by_type {
        let found = line.controls.chunks(1).find(|one| one.iter().all(|control| control.words[CONTROL_TYPE_AT] == wanted));
        found.ok_or(refused(MixerCase::MissingLineControl))?
    } else {
        line.controls
    };
    if usize::try_from(count).ok() != Some(found.len()) {
        return Err(refused(MixerCase::ControlCountMismatch));
    }
    for (index, control) in (0u32..).zip(found) {
        let at = Table { base: array, stride: CONTROL_LEN }.at(index).ok_or(refused(MixerCase::UnwritableMixerControl))?;
        view.write_parts(at, &control.parts(), MixerCase::UnwritableMixerControl)?;
    }
    Ok(Answer::new(MMSYSERR_NOERROR))
}

/// MIXERCONTROLDETAILS (値を一つ、1 チャンネル) を読み、コントロールの番号と値の在りかを返す。
fn details(view: &mut Mixing<'_>, (Mixer(mixer), addr, Flags(flags)): (Mixer, MixerDetailsAt, Flags)) -> Result<(u32, u32), Halt> {
    view.speakers()?;
    if mixer != 0 || flags != 0 {
        view.opened(mixer)?;
    }
    if flags & !OBJECT_HANDLE != 0 {
        return Err(refused(MixerCase::ListTextOrObjectFlags));
    }
    let layout::Details { size, id, channels, multiple, value_size, values } = view.details(addr)?;
    if !single_value(layout::sizes(addr.width()).details, [size, channels, multiple, value_size]) {
        return Err(refused(MixerCase::UnmeasuredControlDetailsForm));
    }
    Ok((id, values))
}

/// mixerGetControlDetailsA。
///
/// # 契約
/// - 拒む: 音の装置の無い機械、開いていない HMIXER、測っていない旗や形の MIXERCONTROLDETAILS、書けない値の入れ物
/// - 後: コントロールがあればその今の値を書いて MMSYSERR_NOERROR、無ければ MIXERR_INVALCONTROL。最後のエラーは変えない @test(prop_volume_controls_tell_the_loudest) @test(sake::guests mixer::the_default_host_matches_windows)
///
/// # Errors
///
/// 拒むものは [`Halt::Refused`]。
pub fn mixer_get_control_details_a(mut view: Mixing<'_>, args: (Mixer, MixerDetailsAt, Flags)) -> Result<Answer, Halt> {
    let (id, values) = details(&mut view, args)?;
    let Some(control) = control(id) else { return Ok(Answer::new(MIXERR_INVALCONTROL)) };
    let word = value(view.loudest, control);
    view.guest.write(Va::new(values), &word.to_le_bytes()).map_err(|_| refused(MixerCase::UnwritableControlDetails))?;
    Ok(Answer::new(MMSYSERR_NOERROR))
}

/// mixerSetControlDetails の新しい大きさ。
///
/// # 契約
/// - 拒む: 音の装置の無い機械、開いていない HMIXER、測っていない旗や形の MIXERCONTROLDETAILS、無いか音量でないコントロール、読めない値
/// - 後: 値がコントロールの Bounds の範囲なら `Some`、外なら `None` @test(prop_volume_controls_tell_the_loudest) @test(sake::guests mixer::the_default_host_matches_windows)
///
/// # Errors
///
/// 拒むものは [`Halt::Refused`]。
pub fn mixer_set_control_details(mut view: Mixing<'_>, args: (Mixer, MixerDetailsAt, Flags)) -> Result<Option<u16>, Halt> {
    let (id, values) = details(&mut view, args)?;
    let control = control(id).filter(|control| control.words[CONTROL_TYPE_AT] == CONTROL_VOLUME).ok_or(refused(MixerCase::SetMissingOrNonVolume))?;
    let [value] = view.words::<1>(values, MixerCase::UnreadableControlDetailsValue)?;
    Ok(u16::try_from(value).ok().filter(|_| (control.bounds[MINIMUM_AT]..=control.bounds[MAXIMUM_AT]).contains(&value)))
}
