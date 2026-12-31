//! DirectDrawCreate・DirectDrawCreateEx・DirectDrawCreateClipper。

use sake_save::Save;
use sake_winapi::args::{ComObject, Flags};
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::{Creating, NewFace, Plan};
use crate::borrow::Surfaces;
use crate::cases::DdrawCase;
use crate::codes::{CLASS_E_NOAGGREGATION, DD_OK, DDERR_INVALIDDIRECTDRAWGUID, DDERR_INVALIDPARAMS, E_INVALIDARG};
use crate::device7::broken;
use crate::drivers::names_display;
use crate::faces::{DrawVersion, Maker};
use crate::held::Device;
use crate::objects::Kind;
use crate::planes::Clipper;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 作る DirectDraw 本体の装置の GUID の番地 `driver` が、参照機の一つの装置を指すか。
///
/// # 契約
/// - 拒む: DDCREATE_HARDWAREONLY (1)・DDCREATE_EMULATIONONLY (2)、読めない GUID なら扱わない使い方
/// - 後: NULL か全て 0 の GUID (最初の装置) か、列挙がモニターに付いた装置に渡す GUID なら真 @test(sake::guests ddenumex::the_default_host_matches_windows)
fn is_display(state: &mut Surfaces<'_>, driver: u32) -> Result<bool, Halt> {
    match driver {
        0 => Ok(true),
        1 | 2 => Err(Halt::Refused(DdrawCase::OtherDisplayDevice.into())),
        _ => {
            let bytes = state.read(Va::new(driver), 16)?;
            Ok(names_display(bytes.first_chunk().ok_or(broken("装置の GUID の長さ"))?))
        }
    }
}

/// 区画を待つ DirectDraw。
#[derive(Clone, Copy, Debug, Save)]
pub struct Founding {
    out: Va,
    version: DrawVersion,
    maker: Maker,
}

/// 新しい DirectDraw の区画を頼む前。
fn found(mut state: Surfaces<'_>, (driver, out, outer): (Va, Va, ComObject), version: DrawVersion, maker: Maker) -> Result<Plan<Founding>, Halt> {
    if outer.0 != 0 {
        return Err(Halt::Refused(DdrawCase::Aggregation.into()));
    }
    if !is_display(&mut state, driver.get())? {
        state.put_words(out, &[0])?;
        return Ok(Plan::Done(DDERR_INVALIDDIRECTDRAWGUID));
    }
    Ok(Plan::Make(NewFace::Draw(version), Founding { out, version, maker }))
}

/// できた区画に DirectDraw を入れ、番地を書く。
fn settle(mut state: Surfaces<'_>, Founding { out, version, maker }: Founding, at: u32) -> Result<u32, Halt> {
    state.table.insert(at, Kind::Device(Box::new(Device::new(version, maker))));
    state.put_words(out, &[at])?;
    Ok(DD_OK)
}

/// DirectDrawCreate。
///
/// # 契約
/// - 拒む: DDCREATE_HARDWAREONLY・DDCREATE_EMULATIONONLY と読めない GUID、集約、書けない出力先なら扱わない使い方。区画が尽きれば上限
/// - 後: IDirectDraw を参照 1 で作り、その番地を書いて DD_OK。参照機に無い装置の GUID なら番地に NULL を書いて DDERR_INVALIDDIRECTDRAWGUID @test(sake::guests ddlegacy::the_default_host_matches_windows) @test(sake::guests ddenumex::the_default_host_matches_windows)
pub struct DirectDrawCreate;

impl Creating for DirectDrawCreate {
    type Args = (Va, Va, ComObject);
    type Pending = Founding;

    fn plan(state: Surfaces<'_>, args: Self::Args) -> Result<Plan<Founding>, Halt> {
        found(state, args, DrawVersion::First, Maker::Old)
    }

    fn finish(state: Surfaces<'_>, founding: Founding, at: u32) -> Result<u32, Halt> {
        settle(state, founding, at)
    }
}

/// DirectDrawCreateEx。IDirectDraw7 でない IID は E_INVALIDARG。
pub struct DirectDrawCreateEx;

impl Creating for DirectDrawCreateEx {
    type Args = (Va, Va, Va, ComObject);
    type Pending = Founding;

    fn plan(mut state: Surfaces<'_>, (driver, out, iid, outer): Self::Args) -> Result<Plan<Founding>, Halt> {
        if outer.0 == 0 && is_display(&mut state, driver.get())? {
            let wanted: [u8; 16] = state.read(iid, 16)?.try_into().map_err(|_| broken("IID の長さ"))?;
            if DrawVersion::of_iid(&wanted) != Some(DrawVersion::Seventh) {
                return Ok(Plan::Done(E_INVALIDARG));
            }
        }
        found(state, (driver, out, outer), DrawVersion::Seventh, Maker::Ex)
    }

    fn finish(state: Surfaces<'_>, founding: Founding, at: u32) -> Result<u32, Halt> {
        settle(state, founding, at)
    }
}

/// DirectDrawCreateClipper が作らずに返す答え。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ClipperRefusal {
    /// 出力先を書かない。
    Untouched(u32),
    /// 出力先へ NULL を書く。
    Cleared(u32),
}

/// DirectDrawCreateClipper の引数が受けられないときの答え。
///
/// # 契約
/// - 後: 集約 (`outer`) が先で、次に NULL の出力先、最後に旗。受けられれば `None` @test(sake::guests ddclipfree::the_default_host_matches_windows) @kani(ddraw_clipper_refusals)
const fn clipper_refusal(flags: u32, out: u32, outer: u32) -> Option<ClipperRefusal> {
    match (outer, out, flags) {
        (1.., _, _) => Some(ClipperRefusal::Untouched(CLASS_E_NOAGGREGATION)),
        (0, 0, _) => Some(ClipperRefusal::Untouched(DDERR_INVALIDPARAMS)),
        (0, 1.., 1..) => Some(ClipperRefusal::Cleared(DDERR_INVALIDPARAMS)),
        (0, 1.., 0) => None,
    }
}

/// DirectDrawCreateClipper。
///
/// # 契約
/// - 拒む: 書けない出力先なら扱わない使い方。区画が尽きれば上限
/// - 後: 集約なら (出力先を書かずに) CLASS_E_NOAGGREGATION、NULL の出力先は DDERR_INVALIDPARAMS、0 でないフラグは NULL を書いて DDERR_INVALIDPARAMS。他はどの DirectDraw の子でもないクリッパを参照 1 で作り、その番地を書いて DD_OK @test(sake::guests ddclipfree::the_default_host_matches_windows)
pub struct FreeClipper;

impl Creating for FreeClipper {
    type Args = (Flags, Va, ComObject);
    type Pending = Va;

    fn plan(mut state: Surfaces<'_>, (flags, out, outer): Self::Args) -> Result<Plan<Va>, Halt> {
        Ok(match clipper_refusal(flags.0, out.get(), outer.0) {
            Some(ClipperRefusal::Untouched(result)) => Plan::Done(result),
            Some(ClipperRefusal::Cleared(result)) => {
                state.put_words(out, &[0])?;
                Plan::Done(result)
            }
            None => Plan::Make(NewFace::Clipper, out),
        })
    }

    fn finish(mut state: Surfaces<'_>, out: Va, at: u32) -> Result<u32, Halt> {
        state.table.insert(at, Kind::Clipper(Clipper { owner: None, hwnd: None, list: None, pending: false }));
        state.put_words(out, &[at])?;
        Ok(DD_OK)
    }
}
