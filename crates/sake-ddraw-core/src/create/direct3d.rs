//! IDirect3D2・3 の CreateViewport・CreateMaterial・CreateLight。参照 1 の物を作り、IDirect3D の参照は増えない。

use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::{Create, Creating, NewFace, Plan};
use crate::borrow::Surfaces;
use crate::cases::DdrawCase;
use crate::codes::DD_OK;
use crate::faces::{Direct3dVersion, Known};
use crate::objects::Kind;
use crate::planes::Owner;
use crate::scene::{Light, Material, Viewport};
use crate::view::MaterialVersion;

/// D3DMATERIAL の大きさ。
const MATERIAL_SIZE: u32 = 80;

/// 区画を待つ間に持つ、出力先と持ち主。
#[derive(Clone, Copy, Debug, Save)]
pub struct Given {
    out: Va,
    owner: Owner,
    version: MaterialVersion,
}

/// `this` の IDirect3D の作る物の、出力先と持ち主。集約は扱わない。
fn given(state: &Surfaces<'_>, (this, out, outer): (ComObject, Va, ComObject)) -> Result<Given, Halt> {
    let Kind::Direct3d { owner, version } = state.table.kind(this.0)? else { return Err(Halt::Refused(DdrawCase::OtherDirectDrawKind.into())) };
    if outer.0 != 0 {
        return Err(Halt::Refused(DdrawCase::Aggregation.into()));
    }
    let version = match version {
        Direct3dVersion::First => MaterialVersion::First,
        Direct3dVersion::Second => MaterialVersion::Second,
        Direct3dVersion::Third | Direct3dVersion::Seventh => MaterialVersion::Third,
    };
    Ok(Given { out, owner: Owner::borrowed(*owner), version })
}

/// できた区画に本体を入れ、番地を書く。
fn place(mut state: Surfaces<'_>, out: Va, at: u32, kind: Kind) -> Result<u32, Halt> {
    state.table.insert(at, kind);
    state.put_words(out, &[at])?;
    Ok(DD_OK)
}

/// CreateViewport。
pub struct NewViewport;

impl Creating for NewViewport {
    type Args = (ComObject, Va, ComObject);
    type Pending = Given;

    fn plan(state: Surfaces<'_>, args: Self::Args) -> Result<Plan<Given>, Halt> {
        Ok(Plan::Make(NewFace::Viewport, given(&state, args)?))
    }

    fn finish(state: Surfaces<'_>, Given { out, owner, version: _ }: Given, at: u32) -> Result<u32, Halt> {
        let viewport = Viewport { owner, device: None, window: None, background: None, lights: Vec::new(), depth: None };
        place(state, out, at, Kind::Viewport(Box::new(viewport)))
    }
}

/// CreateMaterial。大きさの他が 0 の材料を作る。
pub struct NewMaterial;

impl Creating for NewMaterial {
    type Args = (ComObject, Va, ComObject);
    type Pending = Given;

    fn plan(state: Surfaces<'_>, args: Self::Args) -> Result<Plan<Given>, Halt> {
        let given = given(&state, args)?;
        Ok(Plan::Make(NewFace::Material(given.version), given))
    }

    fn finish(state: Surfaces<'_>, Given { out, owner, version }: Given, at: u32) -> Result<u32, Halt> {
        let mut words = [0; 20];
        words[0] = MATERIAL_SIZE;
        place(state, out, at, Kind::Material(Box::new(Material { owner, words, version, faces: Known::new() })))
    }
}

/// CreateLight。記述の無い光を作る。
pub struct NewLight;

impl Creating for NewLight {
    type Args = (ComObject, Va, ComObject);
    type Pending = Given;

    fn plan(state: Surfaces<'_>, args: Self::Args) -> Result<Plan<Given>, Halt> {
        Ok(Plan::Make(NewFace::Light, given(&state, args)?))
    }

    fn finish(state: Surfaces<'_>, Given { out, owner, version: _ }: Given, at: u32) -> Result<u32, Halt> {
        place(state, out, at, Kind::Light(Light { owner, words: Vec::new(), viewport: None }))
    }
}

/// CreateViewport の行。
pub type CreateViewport = Create<NewViewport>;
/// CreateMaterial の行。
pub type CreateMaterial = Create<NewMaterial>;
/// CreateLight の行。
pub type CreateLight = Create<NewLight>;

#[cfg(test)]
mod tests;
