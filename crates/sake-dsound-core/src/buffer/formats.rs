//! 形式と、作った後のバッファの呼び出し (SetFormat・Initialize・Restore)。

use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, refuse_fault};

use super::{Buffers, buffer, buffer_mut, coop_level, resolve};
use crate::access::primary_access;
use crate::bytes::u32_at;
use crate::cases::DsoundCase;
use crate::result::{DS_OK, DSERR_ALLOCATED, DSERR_ALREADYINITIALIZED, DSERR_INVALIDCALL, E_INVALIDARG};
use crate::wave::{Verdict, Wave, verdict};

/// DSBCAPS_PRIMARYBUFFER。
const PRIMARYBUFFER: u32 = 0x1;
/// 二次バッファの大きさの範囲。
const BUFFER_BYTES: std::ops::RangeInclusive<u32> = 4..=0x0FFF_FFFF;
/// WAVEFORMATEX のバイト数。
const HEAD: u32 = 18;

/// ゲストの番地 `at` の形式を読む。
///
/// # Errors
///
/// 読めなければ拒む。
///
/// # 契約
/// - 後: 形式の番号が PCM なら WAVEFORMATEX の 18 バイト (cbSize は 0)、他は cbSize の数だけの続きまで @test(prop_a_wave_is_read_from_memory) @test(sake::guests dsformat::the_default_host_matches_windows)
pub fn read_wave(guest: &mut Guest<'_>, at: Va) -> Result<Wave, Halt> {
    let head: [u8; 18] = refuse_fault(guest.read(at), DsoundCase::UnreadableArgs)?;
    let extension = refuse_fault(guest.read_vec(at.wrapping_add(HEAD), usize::from(Wave::extension_len(&head))), DsoundCase::UnreadableArgs)?;
    Ok(Wave::parse(&head, extension.into_boxed_slice()))
}

/// DSBUFFERDESC のバイト数と形式の番地の組が、バッファを作れるものか: 一次はどちらも 0、二次は形式があり長さが範囲の中。
///
/// # 契約
/// - 後: 一次は `bytes` も `wfx` も 0 のときだけ、二次は `wfx` があり長さが 4 から 0x0FFF_FFFF のときだけ真 @test(prop_a_description_needs_a_format_and_size)
#[must_use]
pub fn described(primary: Primary, bytes: u32, wfx: Va) -> bool {
    if primary.0 { wfx.get() == 0 && bytes == 0 } else { wfx.get() != 0 && BUFFER_BYTES.contains(&bytes) }
}

/// 一次バッファを頼む記述か。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Primary(
    /// DSBCAPS_PRIMARYBUFFER があるか。
    pub bool,
);

/// ゲストの番地 `desc` の DSBUFFERDESC が、バッファを作れるものか。
///
/// # Errors
///
/// 読めなければ拒む。
///
/// # 契約
/// - 後: [`described`] の答え @test(prop_initialize_checks_the_description)
pub fn describes_buffer(guest: &mut Guest<'_>, desc: Va) -> Result<bool, Halt> {
    let head: [u8; 0x14] = refuse_fault(guest.read(desc), DsoundCase::UnreadableArgs)?;
    Ok(described(Primary(u32_at(&head, 4) & PRIMARYBUFFER != 0), u32_at(&head, 8), Va::new(u32_at(&head, 16))))
}

/// `Initialize` — 実機: 引数が揃っていれば作成済みなので DSERR_ALREADYINITIALIZED。装置か記述が NULL なら
/// E_INVALIDARG (dsound.golden の buf-init-*)。
///
/// # Errors
///
/// バッファでないオブジェクトと、読めない記述なら拒む。
///
/// # 契約
/// - 後: 装置か記述が NULL か、記述がバッファを作れないものなら E_INVALIDARG、他は DSERR_ALREADYINITIALIZED @test(prop_initialize_checks_the_description) @test(sake::guests dsoundrandom::the_default_host_matches_windows) @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
pub fn initialize(mut view: Buffers<'_>, (this, ds, desc): (ComObject, ComObject, Va)) -> Result<Answer, Halt> {
    buffer(view.objects, this.0)?;
    if ds.0 == 0 || desc.get() == 0 || !describes_buffer(&mut view.guest, desc)? {
        return Ok(Answer::new(E_INVALIDARG));
    }
    Ok(Answer::new(DSERR_ALREADYINITIALIZED))
}

/// `Restore` — 実機は lost でないバッファでも DS_OK (dsound.golden の buf-restore)。
///
/// # Errors
///
/// バッファでないオブジェクトなら拒む。
///
/// # 契約
/// - 後: DS_OK @test(prop_only_buffers_answer) @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
pub fn restore(view: Buffers<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    buffer(view.objects, this.0)?;
    Ok(Answer::new(DS_OK))
}

/// `SetFormat` — 実機: NULL は E_INVALIDARG。二次バッファでは DSERR_INVALIDCALL。一次バッファは協調レベルの答えで、
/// DS_OK なら形式を覚える (dsound.golden の prim-setfmt)。
///
/// # Errors
///
/// バッファでないオブジェクト、読めない形式、測っていない組の形式、測っていない協調レベルなら拒む。
///
/// # 契約
/// - 後: NULL は E_INVALIDARG、二次は DSERR_INVALIDCALL。一次は協調レベルが 0 か 1 なら DSERR_PRIOLEVELNEEDED で何も変えず、2 か 3 なら形式を覚えて DS_OK。値の合わない形式は協調レベルより先に E_INVALIDARG、WAVEFORMATEXTENSIBLE でない 3 チャンネル以上の PCM は DSERR_ALLOCATED @test(prop_a_primary_format_needs_write_access) @test(sake::guests dsprimary::the_default_host_matches_windows) @test(sake::guests dsformat::the_default_host_matches_windows) @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
pub fn set_format(mut view: Buffers<'_>, (this, wfx): (ComObject, Va)) -> Result<Answer, Halt> {
    if wfx.get() == 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    let Some(device) = buffer(view.objects, this.0)?.primary else {
        return Ok(Answer::new(DSERR_INVALIDCALL));
    };
    let given = read_wave(&mut view.guest, wfx)?;
    let verdict = verdict(given.head());
    match verdict {
        Verdict::Direct | Verdict::Crowded | Verdict::Narrowed | Verdict::Foreign => {}
        Verdict::Invalid => return Ok(Answer::new(E_INVALIDARG)),
        Verdict::Unmeasured => return Err(Halt::Refused(DsoundCase::UnmeasuredFormat.into())),
    }
    let answer = primary_access(coop_level(view.objects, device)?).ok_or(Halt::Refused(DsoundCase::PrimaryAtWriteLevel.into()))?.set_format;
    if answer != DS_OK {
        return Ok(Answer::new(answer));
    }
    if verdict == Verdict::Crowded {
        return Ok(Answer::new(DSERR_ALLOCATED));
    }
    let target = resolve(view.objects, this.0)?;
    let buffer = buffer_mut(view.objects, target)?;
    buffer.wave = given.kept();
    Ok(Answer::new(DS_OK))
}
