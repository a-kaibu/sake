//! 面と Direct3D 6 までの装置の QueryInterface。面の装置の GUID は Direct3D 2 の装置を作る。

use sake_num::guid;
use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::Lent;
use super::query::iid_at;
use crate::borrow::Surfaces;
use crate::cases::DdrawCase;
use crate::codes::{DD_OK, E_INVALIDARG, E_NOINTERFACE};
use crate::create::device::{Opening, device_face, open, opening};
use crate::create::face::Face;
use crate::create::{Make, NewFace};
use crate::devices::{DeviceFace, Edition, Entry, Named, Refusal, rasterizer_of};
use crate::faces::{Maker, SurfaceVersion, TextureVersion};

#[cfg(test)]
mod tests;

const IID_IDIRECTDRAWGAMMACONTROL: [u8; 16] = guid(0x69C11C3E_B46B_11D1_AD7A_00C04FC29B4E);
const IID_IDIRECTDRAWCOLORCONTROL: [u8; 16] = guid(0x4B9F0EE0_0D7E_11D0_9B06_00A0C903A3B8);

/// 区画を待つ問い合わせ。
#[derive(Clone, Copy, Debug, Save)]
pub enum Awaited {
    /// 版ごとのインターフェイス。
    Face(Lent),
    /// 面の Direct3D 2 の装置。
    Device {
        /// 作る装置。
        opening: Opening,
        /// 番地を書く所。
        out: Va,
    },
}

type Asking = Result<Step<Make, Awaited>, Halt>;

/// `value` で終える。
const fn answer(value: u32) -> Asking {
    Ok(Step::Done(Answer::new(value)))
}

/// 出力先へ NULL を書いて `value` を返す。
fn refuse(state: &mut Surfaces<'_>, out: Va, value: u32) -> Asking {
    state.put_words(out, &[0])?;
    answer(value)
}

/// インターフェイス `at` の参照を増やして `out` へ書き、DD_OK。
fn give(state: &mut Surfaces<'_>, out: Va, at: u32) -> Asking {
    state.lend(out, ComObject(at))?;
    answer(DD_OK)
}

/// `face` を渡す。まだ無ければ区画を頼む。
fn hand(state: &mut Surfaces<'_>, face: Face, out: Va) -> Asking {
    match state.table.known_face(face)? {
        Some(at) => give(state, out, at),
        None => Ok(Step::Ask(Make(NewFace::Of(face)), Awaited::Face(Lent { face, out, valid: None }))),
    }
}

/// 面 `this` に装置の GUID `wanted` を問い合わせる (Direct3D 2 の装置)。同じ面の装置はいつも同じ番地。
fn drawing(state: &mut Surfaces<'_>, (this, out): (u32, Va), wanted: &[u8; 16], maker: Maker) -> Asking {
    let named = Named::of(wanted);
    if rasterizer_of(named, Entry::Early) == Err(Refusal::Invalid) {
        return refuse(state, out, maker.no_surface_interface());
    }
    let surface = state.table.surface(this)?;
    if let Some(known) = surface.device {
        if Named::Drawing(state.table.any_device7(known)?.rasterizer) != named {
            return Err(Halt::Refused(DdrawCase::SecondDeviceOfSurface.into()));
        }
        return give(state, out, known);
    }
    let owner = surface.owner.face;
    match opening(state, (owner, this), named, Edition::First { counts: this })? {
        Ok(opening) => Ok(Step::Ask(Make(device_face(opening.edition())), Awaited::Device { opening, out })),
        Err(E_INVALIDARG) => refuse(state, out, maker.no_surface_interface()),
        Err(error) => refuse(state, out, error),
    }
}

/// 面の QueryInterface の始め。
fn surface_query(state: &mut Surfaces<'_>, (this, iid, out): (ComObject, Va, Va)) -> Asking {
    let owner = state.table.surface(this.0)?.owner.face;
    let maker = state.table.directdraw(owner)?.maker;
    if out.get() == 0 {
        return answer(E_INVALIDARG);
    }
    let wanted = iid_at(state, iid)?;
    let core = state.table.core_of(this.0);
    match (SurfaceVersion::of_iid(&wanted), TextureVersion::of_iid(&wanted, maker), wanted) {
        (Some(version), _, _) => hand(state, Face::Surface { core, version }, out),
        (None, Some(version), _) => hand(state, Face::Texture { core, version }, out),
        (None, None, IID_IDIRECTDRAWGAMMACONTROL) => hand(state, Face::Gamma { core }, out),
        (None, None, IID_IDIRECTDRAWCOLORCONTROL) => refuse(state, out, E_NOINTERFACE),
        (None, None, _) if maker == Maker::Ex => refuse(state, out, maker.no_surface_interface()),
        (None, None, _) => drawing(state, (this.0, out), &wanted, maker),
    }
}

/// 頼んだ区画 `at` ができた後。
fn arrived(mut state: Surfaces<'_>, awaited: Awaited, at: u32) -> Asking {
    match awaited {
        Awaited::Face(lent) => {
            state.table.add_face(lent.face, at)?;
            give(&mut state, lent.out, at)
        }
        Awaited::Device { opening, out } => {
            open(&mut state, opening, at)?;
            state.table.surface_mut(opening.target())?.device = Some(at);
            give(&mut state, out, at)
        }
    }
}

/// 面の QueryInterface。
///
/// # 契約
/// - 拒む: 面でない、DirectDrawCreate の面への IDirect3DTexture・2、IDirectDrawGammaControl、読めない IID か書けない出力先なら扱わない使い方。区画が尽きれば上限
/// - 後: NULL の出力先は E_INVALIDARG。どの版でも同じ面の版ごとの番地を、参照を増やして書いて DD_OK。IDirectDrawColorControl は NULL を書いて E_NOINTERFACE、知らない IID は NULL を書いて [`Maker::no_surface_interface`] @test(ddraw_surfaces_answer_with_one_face_per_version) @test(sake::guests ddfaces::the_default_host_matches_windows)
pub struct QuerySurface;

impl Operation for QuerySurface {
    type Args = (ComObject, Va, Va);
    type State<'a> = Surfaces<'a>;
    type Ask = Make;
    type Next = Awaited;

    fn start(mut state: Surfaces<'_>, args: Self::Args) -> Asking {
        surface_query(&mut state, args)
    }

    fn resume(state: Surfaces<'_>, awaited: Awaited, at: u32) -> Asking {
        arrived(state, awaited, at)
    }
}

/// IDirect3DDevice・2・3 の QueryInterface。参照はどのインターフェイスも一つの数で数える。Direct3D 2 の装置は面の集まりの一つで、問い合わせは面が答える。
pub struct QueryDevice;

impl Operation for QueryDevice {
    type Args = (ComObject, Va, Va);
    type State<'a> = Surfaces<'a>;
    type Ask = Make;
    type Next = Awaited;

    fn start(mut state: Surfaces<'_>, (this, iid, out): Self::Args) -> Asking {
        let core = state.table.core_of(this.0);
        let edition = state.table.early(core)?.edition;
        if let Edition::First { counts } = edition {
            return surface_query(&mut state, (ComObject(counts), iid, out));
        }
        let wanted = iid_at(&mut state, iid)?;
        match DeviceFace::of_iid(&wanted, edition.face()) {
            None => refuse(&mut state, out, E_NOINTERFACE),
            Some(face) if face == edition.face() => give(&mut state, out, core),
            Some(face) => hand(&mut state, Face::Device { core, face }, out),
        }
    }

    fn resume(state: Surfaces<'_>, awaited: Awaited, at: u32) -> Asking {
        arrived(state, awaited, at)
    }
}
