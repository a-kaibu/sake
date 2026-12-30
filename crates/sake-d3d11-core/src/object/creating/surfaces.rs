//! IDXGIDevice::CreateSurface。面は DEFAULT のテクスチャなので、中身はホストが持つ。

use sake_winapi::error::WinError;
use sake_raster::shading::contents::Contents;
use sake_save::Save;
use sake_winapi::args::{ComObject, Param};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::resources::child_of;
use super::{Creating, S_OK, words};
use crate::address::Table;
use crate::cases::D3d11CoreCase;
use crate::describe::{plane, surface_bind};
use crate::faces::Face;
use crate::object::lookup::{device, missing};
use crate::object::making::Making;
use crate::object::parts::Memory;
use crate::refusal::refusal;

/// DXGI_ERROR_INVALID_CALL。
const INVALID_CALL: u32 = 0x887A_0001;

/// CreateSurface の引数。装置・説明・数・使い道・共有の指定・出力先。
type Args = (ComObject, Va, Param, Param, Va, Va);

/// 並べている途中の面。引数と、見せた面の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Surfacing {
    device: u32,
    desc: u32,
    count: u32,
    usage: u32,
    out: u32,
    slot: u32,
}

/// 一歩。
type Surfaced = Result<Step<Making, Surfacing>, Halt>;

/// 説明から、面一枚の説明の語を作る。作れないなら返す値。
fn surface_words(creating: &mut Creating<'_>, desc: Va, usage: u32) -> Result<Result<[u32; 11], u32>, Halt> {
    let [width, height, format, samples, quality]: [u32; 5] = words(&mut creating.guest, desc)?.ok_or_else(|| Halt::Refused(D3d11CoreCase::BadPointer.into()))?;
    let bind = match surface_bind(usage).ok_or_else(|| Halt::Refused(D3d11CoreCase::SurfaceUsage.into()))? {
        Ok(bind) => bind,
        Err(refused) => return Ok(Err(refusal(refused)?)),
    };
    let words = [width, height, 1, 1, format, samples, quality, 0, bind, 0, 0];
    Ok(match plane(words) {
        Ok(_) => Ok(words),
        Err(refused) => Err(refusal(refused)?),
    })
}

/// 次の面を頼むか、数だけ並べ終えていれば答える。
fn next(mut creating: Creating<'_>, at: Surfacing) -> Surfaced {
    let words = match surface_words(&mut creating, Va::new(at.desc), at.usage)? {
        Ok(words) => words,
        Err(code) => return Ok(Step::Done(Answer::new(code))),
    };
    if at.slot >= at.count {
        return Ok(Step::Done(Answer::new(S_OK)));
    }
    let (device, _) = device(creating.objects, at.device)?;
    let resource = plane(words).map_err(|_| missing("確かめた面の説明が拒まれた"))?;
    let memory = || Halt::Refused(D3d11CoreCase::SurfaceMemory.into());
    let len = resource.allocation().ok_or_else(memory)?;
    let len = usize::try_from(len).map_err(|_| memory())?;
    let resource = resource.holding(Memory::Host(Contents::of(vec![0; len])));
    Ok(Step::Ask(Making { which: child_of(device, resource), face: Face::Main, then: Some(Face::DxgiSurface) }, at))
}

/// IDXGIDevice::CreateSurface。
///
/// sake の描画は呼んだ時に終わるので、面の中身は呼んだ時から読める。
///
/// # 契約
/// - 拒む: 装置でない、中身のある共有の指定、測っていない使い道や形、読み書きできない番地
/// - 後: 共有の指定が空なら最後のエラーを ERROR_MOD_NOT_FOUND にして DXGI_ERROR_INVALID_CALL。誤った説明や使い道は E_INVALIDARG。他は数だけの新しいテクスチャの IDXGISurface を並べて S_OK。作らなければ出力先に触らない @test(sake_d3d11_core::object::creating::tests::surfaces_are_listed_one_by_one) @test(sake::guests dxgiwork::the_default_host_matches_windows)
pub struct CreateSurface;

impl Operation for CreateSurface {
    type Args = Args;
    type State<'a> = Creating<'a>;
    type Ask = Making;
    type Next = Surfacing;

    fn start(mut creating: Creating<'_>, (this, desc, count, usage, shared, out): Self::Args) -> Surfaced {
        device(creating.objects, this.0)?;
        if shared.get() != 0 {
            let [handle] = creating.guest.words(shared)?;
            if handle != 0 {
                return Err(Halt::Refused(D3d11CoreCase::SharedSurface.into()));
            }
            return Ok(Step::Done(Answer::fail(WinError::MOD_NOT_FOUND, INVALID_CALL)));
        }
        next(creating, Surfacing { device: this.0, desc: desc.get(), count: count.0, usage: usage.0, out: out.get(), slot: 0 })
    }

    fn resume(mut creating: Creating<'_>, at: Surfacing, address: u32) -> Surfaced {
        let place = Table { base: at.out, stride: 4 }.at(at.slot).ok_or_else(|| Halt::Refused(D3d11CoreCase::BadPointer.into()))?;
        creating.guest.write(Va::new(place), &address.to_le_bytes())?;
        let slot = at.slot.checked_add(1).ok_or_else(|| missing("面の数があふれた"))?;
        next(creating, Surfacing { slot, ..at })
    }
}
