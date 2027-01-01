//! 印刷機でない DC への印刷の関数と、機器の機能を呼ぶ関数 (CI の Windows の guest/printdc.golden)。メモリ DC と画面の DC は
//! 同じ答え。sake に印刷機は無いので、DC はどれも印刷機でない。

#[cfg(test)]
mod tests;

use sake_winapi::args::{Hdc, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use crate::cases::Gdi32Case;
use crate::dc::Dcs;
use crate::dc::calls::Origin;
use crate::dibits::gamma_ramp;

/// SP_ERROR。
const SP_ERROR: u32 = 0xFFFF_FFFF;
/// `QUERYESCSUPPORT`。
const QUERY: u32 = 8;
/// 画面の機器が受けると答える番号の 2 つ。呼んだときの答えは、入力が無ければ 0。
const SUPPORTED: [u32; 2] = [0x100, 0xC01];
/// 入力が NULL だと `ERROR_INVALID_PARAMETER` で失敗する番号の、`QUERYESCSUPPORT` でない方。
const WANTS_INPUT: u32 = 5;
/// `ExtEscape` が 0 で埋める出力の長さの、受ける上限。
const LARGEST_OUTPUT: u32 = 0x1_0000;
/// 色の管理を使わない DC への ColorMatchToTarget の誤り番号。
const NOT_MANAGED: WinError = WinError::code::<0x7E2>();
/// ICM_OFF。
const ICM_OFF: u32 = 1;

/// 印刷機でない DC か。
fn is_dc(dcs: &mut dyn Dcs, dc: Hdc) -> bool {
    dcs.attributes_mut(dc).is_some()
}

/// 扱わない理由で止まる。
fn refused(case: Gdi32Case) -> Halt {
    Halt::Refused(case.into())
}

/// `StartDocA`・`StartDocW`・`SetAbortProc`: -1。DC でないハンドルは `ERROR_INVALID_HANDLE`。
///
/// # Errors
///
/// 無い。
pub fn start_doc(state: Origin<'_>, (dc, _): (Hdc, Va)) -> Result<Answer, Halt> {
    Ok(if is_dc(state.dcs, dc) { Answer::new(SP_ERROR) } else { Answer::fail(WinError::INVALID_HANDLE, SP_ERROR) })
}

/// `StartPage`・`EndPage`・`EndDoc`・`AbortDoc`: -1 と `ERROR_INVALID_HANDLE`。
///
/// # Errors
///
/// 無い。
pub const fn page(_: Origin<'_>, _: (Hdc,)) -> Result<Answer, Halt> {
    Ok(Answer::fail(WinError::INVALID_HANDLE, SP_ERROR))
}

/// `GdiComment`: メタファイルでない DC には何もせず TRUE (DC でないハンドルにも)。
///
/// # Errors
///
/// 無い。
pub const fn comment(_: Origin<'_>, _: (Hdc, Number, Va)) -> Result<Answer, Halt> {
    Ok(Answer::new(TRUE))
}

/// `QUERYESCSUPPORT` が聞いた番号。入力が 4 バイトより短いか NULL なら `None`。
fn asked(state: &mut Origin<'_>, size: Number, input: Va) -> Result<Option<u32>, Halt> {
    if size.0 < 4 || input.get() == 0 {
        return Ok(None);
    }
    Ok(Some(u32::from_le_bytes(state.guest.read(input)?)))
}

/// `Escape`。DC には、聞かれた番号が受けるものなら 1、他の番号は 0。入力の無い `QUERYESCSUPPORT` と 5 は -1 と
/// `ERROR_INVALID_PARAMETER`。DC でないハンドルは 0 と `ERROR_INVALID_HANDLE` で、`QUERYESCSUPPORT` だけは自身と受ける番号に 1。
///
/// # Errors
///
/// 測っていない形 (受ける番号を入力付きで呼ぶ、入力の無い聞き方以外の短い入力)。
pub fn escape(mut state: Origin<'_>, (dc, code, size, input, _): (Hdc, Number, Number, Va, Va)) -> Result<Answer, Halt> {
    let known = is_dc(state.dcs, dc);
    if code.0 == QUERY {
        let Some(asked) = asked(&mut state, size, input)? else {
            if known && size.0 == 0 {
                return Ok(Answer::fail(WinError::INVALID_PARAMETER, SP_ERROR));
            }
            return Err(refused(Gdi32Case::EscapeInput));
        };
        let taken = SUPPORTED.contains(&asked) || (!known && asked == QUERY);
        return Ok(Answer::new(u32::from(taken)));
    }
    if !known {
        if code.0 == WANTS_INPUT {
            return Err(refused(Gdi32Case::EscapeInput));
        }
        return Ok(Answer::fail(WinError::INVALID_HANDLE, 0));
    }
    match code.0 {
        WANTS_INPUT if size.0 == 0 => Ok(Answer::fail(WinError::INVALID_PARAMETER, SP_ERROR)),
        WANTS_INPUT => Err(refused(Gdi32Case::EscapeInput)),
        code if SUPPORTED.contains(&code) && size.0 != 0 => Err(refused(Gdi32Case::EscapeInput)),
        _ => Ok(Answer::new(0)),
    }
}

/// `ExtEscape`。DC には 0 で、出力の入れ物を 0 で埋める。DC でないハンドルは 0 と `ERROR_INVALID_HANDLE`。
///
/// # Errors
///
/// 受ける番号を入力付きで呼ぶ形、長すぎる出力、書けない出力。
pub fn ext_escape(mut state: Origin<'_>, (dc, code, size, _, out_size, out): (Hdc, Number, Number, Va, Number, Va)) -> Result<Answer, Halt> {
    if !is_dc(state.dcs, dc) {
        return Ok(Answer::fail(WinError::INVALID_HANDLE, 0));
    }
    if SUPPORTED.contains(&code.0) && size.0 != 0 {
        return Err(refused(Gdi32Case::EscapeInput));
    }
    if out.get() != 0 {
        if out_size.0 > LARGEST_OUTPUT {
            return Err(refused(Gdi32Case::EscapeOutput));
        }
        let zeros = vec![0; usize::try_from(out_size.0).map_err(|_| refused(Gdi32Case::EscapeOutput))?];
        state.guest.write(out, &zeros)?;
    }
    Ok(Answer::new(0))
}

/// `SetDeviceGammaRamp`: 画面は色をそのまま出すので、受けるのは今の表 ([`gamma_ramp`]) と同じ表だけ。DC には TRUE で最後の
/// エラーを 0 にする。NULL の表は `ERROR_INVALID_PARAMETER`、NULL の DC は何も変えず FALSE、他のハンドルは最後のエラーを 0 に
/// して FALSE。
///
/// # Errors
///
/// 色を変える表 (ホストの画面に当てられない) と、読めない表。
pub fn set_device_gamma_ramp(mut state: Origin<'_>, (dc, ramp): (Hdc, Va)) -> Result<Answer, Halt> {
    if ramp.get() == 0 {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
    }
    if dc.0 == 0 {
        return Ok(Answer::new(FALSE));
    }
    if !is_dc(state.dcs, dc) {
        return Ok(Answer::fail(WinError::SUCCESS, FALSE));
    }
    if state.guest.read::<1536>(ramp)?.as_slice() != gamma_ramp().as_slice() {
        return Err(refused(Gdi32Case::GammaRampChange));
    }
    Ok(Answer::fail(WinError::SUCCESS, TRUE))
}

/// `ColorMatchToTarget`: 色の管理を切った DC では FALSE と 2018、NULL は `ERROR_INVALID_PARAMETER`。
///
/// # Errors
///
/// 色の管理を入れた DC。
pub fn color_match_to_target(state: Origin<'_>, (dc, _, _): (Hdc, Hdc, Number)) -> Result<Answer, Halt> {
    if dc.0 == 0 {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
    }
    if state.dcs.attributes_mut(dc).is_some_and(|attributes| attributes.icm() != ICM_OFF) {
        return Err(refused(Gdi32Case::ManagedColorMatch));
    }
    Ok(Answer::fail(NOT_MANAGED, FALSE))
}

/// `ResetDCA`・`ResetDCW` の NULL の指定: 印刷機でない DC は NULL。DC でないハンドルは `ERROR_INVALID_HANDLE`。
///
/// # Errors
///
/// NULL でない指定。
pub fn reset_dc(state: Origin<'_>, (dc, mode): (Hdc, Va)) -> Result<Answer, Halt> {
    if mode.get() != 0 {
        return Err(refused(Gdi32Case::ResetWithMode));
    }
    Ok(if is_dc(state.dcs, dc) { Answer::new(0) } else { Answer::fail(WinError::INVALID_HANDLE, 0) })
}
