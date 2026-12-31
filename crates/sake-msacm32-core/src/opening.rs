//! 駆動部を開くことと閉じること (acmDriverOpen・acmDriverClose)。足した駆動部は仕事の手順を頼む。決まりは Windows 実機
//! (guest/dxsound.golden・guest/acmedge.golden・guest/acmuser.golden) で測った。

use sake_winapi::args::{AcmHandle, Flags};
use sake_winapi::error::WinError;
use sake_winapi::portable::HandleOut;
use sake_winapi::step::{Answer, Halt, Step};

use crate::answers::{INVALFLAG, INVALHANDLE, INVALPARAM, NOERROR};
use crate::builtin::{AcmDriver, Place};
use crate::cases::Msacm32Case;
use crate::driven::{Call, Drive, Driven, Turn, View, put};
use crate::drivers;

#[cfg(test)]
mod tests;

/// 駆動部 `driver` を使った成功の答え。別のファイルの駆動部は最後のエラーを 0 にする。
const fn served(driver: &AcmDriver) -> Answer {
    if driver.is_codec() { Answer::fail(WinError::SUCCESS, NOERROR) } else { Answer::new(NOERROR) }
}

/// acmDriverOpen。
///
/// # 契約
/// - 後: 出力先が NULL なら MMSYSERR_INVALPARAM。他は出力先を NULL にし、0 でない旗は MMSYSERR_INVALFLAG、知らない駆動部は MMSYSERR_INVALHANDLE。足した駆動部は DRV_OPEN を送る手順を頼み、他は開いた HACMDRIVER を書いて MMSYSERR_NOERROR @test(prop_the_driver_calls_answer_for_any_handle) @test(sake::guests acmedge::the_default_host_matches_windows) @test(sake::guests acmuser::the_default_host_matches_windows) @test(sake::guests dxsound::the_default_host_matches_windows)
pub type Open = Driven<OpenCall>;

/// [`Open`] の中身。
pub enum OpenCall {}

impl Call for OpenCall {
    type State<'a> = View<'a>;
    type Args = (HandleOut, AcmHandle, Flags);

    fn start(mut view: View<'_>, (out, id, flags): Self::Args) -> Result<Turn, Halt> {
        if out.at().get() == 0 {
            return Ok(Step::Done(Answer::new(INVALPARAM)));
        }
        put(&mut view.guest, out.at(), &out.encoded(0))?;
        if flags.0 != 0 {
            return Ok(Step::Done(Answer::new(INVALFLAG)));
        }
        let handles = view.handles;
        let own = handles.own_listed(id.0).and_then(|serial| handles.added.get(&serial).map(|added| (serial, added.whom)));
        if let Some((serial, whom)) = own {
            return Ok(Step::Ask(Drive(drivers::Operation::Open { serial, whom, out }), ()));
        }
        let Some((place, driver)) = Place::listed(id.0).and_then(|place| place.driver().map(|driver| (place, driver))) else {
            return Ok(Step::Done(Answer::new(INVALHANDLE)));
        };
        let handle = handles.issue_open().ok_or(Halt::Refused(Msacm32Case::DriversRunOut.into()))?;
        put(&mut view.guest, out.at(), &out.encoded(handle))?;
        handles.open.insert(handle, place);
        Ok(Step::Done(served(driver)))
    }
}

/// acmDriverClose。
///
/// # 契約
/// - 後: 足した駆動部の HACMDRIVER は、0 でない旗なら MMSYSERR_INVALFLAG、他は DRV_CLOSE を送る手順を頼む。開いていない HACMDRIVER は旗によらず MMSYSERR_INVALHANDLE、0 でない旗は MMSYSERR_INVALFLAG、他は閉じて MMSYSERR_NOERROR @test(prop_the_driver_calls_answer_for_any_handle) @test(sake::guests acmedge::the_default_host_matches_windows) @test(sake::guests acmuser::the_default_host_matches_windows) @test(sake::guests dxsound::the_default_host_matches_windows)
pub type Close = Driven<CloseCall>;

/// [`Close`] の中身。
pub enum CloseCall {}

impl Call for CloseCall {
    type State<'a> = View<'a>;
    type Args = (AcmHandle, Flags);

    fn start(view: View<'_>, (handle, flags): Self::Args) -> Result<Turn, Halt> {
        let handles = view.handles;
        if let Some(open) = handles.opened_own.get(&handle.0).copied() {
            return Ok(if flags.0 != 0 {
                Step::Done(Answer::new(INVALFLAG))
            } else {
                Step::Ask(Drive(drivers::Operation::Close { handle: handle.0, whom: open.whom }), ())
            });
        }
        let Some(driver) = handles.opened(handle.0) else { return Ok(Step::Done(Answer::new(INVALHANDLE))) };
        if flags.0 != 0 {
            return Ok(Step::Done(Answer::new(INVALFLAG)));
        }
        handles.open.remove(&handle.0);
        Ok(Step::Done(served(driver)))
    }
}
