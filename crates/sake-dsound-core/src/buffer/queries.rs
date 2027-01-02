//! バッファを尋ねる方法。

use sake_winapi::args::{ComObject, DataLength};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, refuse_fault};

use crate::cases::DsoundCase;

use super::{Buffers, buffer, coop_level, put};
use crate::access::primary_access;
use crate::caps::caps_flags;
use crate::result::{DS_OK, E_INVALIDARG};

/// GetCaps — 実機: flags は作ったときの制御から [`caps_flags`] で決まる、bytes はバッファの大きさ
/// (dsound.golden の buf-caps-flags=0xe8・buf-caps-bytes)。
///
/// # Errors
///
/// バッファでないオブジェクトか、書けない出力先なら拒む。
///
/// # 契約
/// - 後: 大きさが 20 でなければ E_INVALIDARG で書かず、20 なら実機のバッファの能力を書いて DS_OK (guest/dsoundrest.golden の caps-size) @test(sake::guests dsoundrest::the_default_host_matches_windows) @test(prop_the_queries_report_the_buffer) @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
pub fn get_caps(mut view: Buffers<'_>, (this, caps): (ComObject, Va)) -> Result<Answer, Halt> {
    let buffer = buffer(view.objects, this.0)?;
    let [size] = refuse_fault(view.guest.words::<1>(caps), DsoundCase::UnreadableArgs)?;
    if size != 20 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    let words = [20, caps_flags(buffer.flags), buffer.bytes.get(), 0, 0];
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    put(&mut view.guest, caps, &bytes)?;
    Ok(Answer::new(DS_OK))
}

/// GetCurrentPosition — 再生位置と書き込み位置。再生位置は時計で進み、書き込み位置は再生中なら再生位置に一秒の
/// 1/100 の余地を足したもの。止まっていれば再生位置と同じ。一次バッファの位置は、書き込みの協調レベルより下では
/// 答えない。
///
/// # Errors
///
/// バッファでないオブジェクト、書けない出力先、測っていない協調レベルの一次バッファなら拒む。
///
/// # 契約
/// - 後: NULL でない出力先へ位置を書いて DS_OK。一次バッファは協調レベルの答えで、何も書かない @test(prop_the_queries_report_the_buffer) @test(prop_a_primary_position_needs_write_access) @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
pub fn get_current_position(mut view: Buffers<'_>, (this, play, write): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    let buffer = buffer(view.objects, this.0)?;
    let (position, write_position) = (buffer.seen_position(view.now), buffer.write_position(view.now));
    if let Some(device) = buffer.primary
        && let Some(access) = primary_access(coop_level(view.objects, device)?)
    {
        return Ok(Answer::new(access.lock));
    }
    for (out, value) in [(play, position), (write, write_position)] {
        if out.get() != 0 {
            put(&mut view.guest, out, &value.to_le_bytes())?;
        }
    }
    Ok(Answer::new(DS_OK))
}

/// GetFormat — 作ったときの形式を写す (dsound.golden の buf-fmt-*)。
///
/// # Errors
///
/// バッファでないオブジェクトか、書けない出力先なら拒む。
///
/// # 契約
/// - 後: 今の形式の全てのバイトを `wfx` に、その数を `written` に書いて DS_OK (NULL の出力には書かない)。`size` が足りなければ何も書かずに E_INVALIDARG @test(prop_the_format_is_copied_out_when_it_fits) @test(sake::guests dsformat::the_default_host_matches_windows) @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
pub fn get_format(mut view: Buffers<'_>, (this, wfx, size, written): (ComObject, Va, DataLength, Va)) -> Result<Answer, Halt> {
    let format = buffer(view.objects, this.0)?.wave.bytes();
    let needed = u32::try_from(format.len()).map_err(|_| Halt::Broken(sake_core::end::Broken::State("音の形式の長さ")))?;
    if wfx.get() != 0 {
        if size.0 < needed {
            return Ok(Answer::new(E_INVALIDARG));
        }
        put(&mut view.guest, wfx, &format)?;
    }
    if written.get() != 0 {
        put(&mut view.guest, written, &needed.to_le_bytes())?;
    }
    Ok(Answer::new(DS_OK))
}

/// GetStatus — 再生 1・ループ 4。ループでなければ終わりに着くと消える。
///
/// # Errors
///
/// バッファでないオブジェクトか、書けない出力先なら拒む。
///
/// # 契約
/// - 後: 再生 1・ループ 4 の状態を書いて DS_OK @test(prop_the_queries_report_the_buffer) @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
pub fn get_status(mut view: Buffers<'_>, (this, status): (ComObject, Va)) -> Result<Answer, Halt> {
    let buffer = buffer(view.objects, this.0)?;
    let playing = buffer.is_playing(view.now);
    let value = u32::from(playing) | if playing && buffer.is_looping() { 4 } else { 0 };
    put(&mut view.guest, status, &value.to_le_bytes())?;
    Ok(Answer::new(DS_OK))
}
