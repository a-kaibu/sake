//! DirectDraw・IDirect3D7・Direct3D の装置と頂点バッファの QueryInterface と、IDirect3DDevice3::GetDirect3D。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_num::guid;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{Found, LendFace, Lending, Lent};
use crate::borrow::Surfaces;
use crate::cases::DdrawCase;
use crate::codes::{DD_OK, E_INVALIDARG};
use crate::create::face::Face;
use crate::device7::broken;
use crate::devices::Edition;
use crate::faces::{Direct3dVersion, DrawVersion};
use crate::held::VertexBufferVersion;
use crate::objects::Kind;

const E_NOINTERFACE: u32 = 0x8000_4002;

const IID_IDIRECT3DDEVICE7: [u8; 16] = guid(0xF5049E79_4861_11D2_A407_00A0C90629A8);
const IID_IUNKNOWN: [u8; 16] = guid(0x00000000_0000_0000_C000_000000000046);
const IID_IDIRECT3DVERTEXBUFFER: [u8; 16] = guid(0x7A503555_4A83_11D1_A5DB_00A0C90367F8);
const IID_IDIRECT3DVERTEXBUFFER7: [u8; 16] = guid(0xF5049E7D_4861_11D2_A407_00A0C90629A8);

/// 問い合わせの IID。
pub(super) fn iid_at(state: &mut Surfaces<'_>, at: Va) -> Result<[u8; 16], Halt> {
    state.read(at, 16)?.try_into().map_err(|_| broken("IID の長さ"))
}

/// 自分のインターフェイスだけを持つ物の IID。
///
/// # 契約
/// - 拒む: IDirect3DDevice7 と IDirect3DVertexBuffer7 の他の物は `None`
/// - 後: 物のインターフェイスの IID @kani(ddraw_child_answers_its_own_iid) @test(sake::guests d3d7misc::the_default_host_matches_windows) @test(sake::guests d3d7load::the_default_host_matches_windows)
const fn own_iid(kind: &Kind) -> Option<[u8; 16]> {
    match kind {
        Kind::Device7(_) => Some(IID_IDIRECT3DDEVICE7),
        Kind::VertexBuffer7(buffer) => Some(match buffer.version {
            VertexBufferVersion::First => IID_IDIRECT3DVERTEXBUFFER,
            VertexBufferVersion::Seventh => IID_IDIRECT3DVERTEXBUFFER7,
        }),
        Kind::Texture { .. } | Kind::Gamma { .. } | Kind::Direct3d { .. } | Kind::Device(_) | Kind::DrawFace { .. } | Kind::Surface(_) | Kind::SurfaceFace { .. } | Kind::Palette(_) | Kind::Clipper(_) | Kind::DeviceFace { .. } | Kind::Viewport(_) | Kind::Material(_) | Kind::Light(_) | Kind::MaterialFace { .. } | Kind::ExecuteBuffer(_) => None,
    }
}

/// 自分のインターフェイスだけを持つ物の QueryInterface: IDirect3DDevice7 と IDirect3DVertexBuffer7。自らの IID なら参照を増やして自らを
/// 書いて DD_OK、ほかは E_NOINTERFACE。
///
/// # Errors
///
/// 装置か頂点バッファでないか、読めない IID か書けない出力先なら扱わない使い方。参照の数があふれれば上限。
pub fn query_interface_child(mut state: Surfaces<'_>, (this, iid, out): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    let kind = state.table.kind(this.0)?;
    let own = own_iid(kind).ok_or(Halt::Refused(DdrawCase::OtherDirectDrawKind.into()))?;
    // Direct3D 6 の頂点バッファは IUnknown にも自らを返す (実機: d3d6vb.golden)。
    let unknown = matches!(kind, Kind::VertexBuffer7(buffer) if buffer.version == VertexBufferVersion::First);
    let asked = iid_at(&mut state, iid)?;
    if asked != own && !(unknown && asked == IID_IUNKNOWN) {
        // Direct3D 6 の頂点バッファは、断るときに NULL を書く (実機: d3d6vb.golden)。
        if unknown {
            state.put_words(out, &[0])?;
        }
        return Ok(Answer::new(E_NOINTERFACE));
    }
    state.lend(out, this)?;
    Ok(Answer::new(DD_OK))
}

/// DirectDraw と IDirect3D7 の QueryInterface。IDirect3D7 は DirectDraw と同じ一つの物で、互いに問い合わせられる。
///
/// # 契約
/// - 後: NULL の出力先は E_INVALIDARG。DirectDraw のどの版でも同じ本体の版ごとの番地を、DirectDrawCreateEx で作った DirectDraw なら IDirect3D7 も、参照を増やして書いて DD_OK。ほかは NULL を書いて E_NOINTERFACE @test(sake::guests ddfaces::the_default_host_matches_windows) @test(sake::guests ddshare::the_default_host_matches_windows)
pub struct Draw;

impl Lending for Draw {
    type Args = (ComObject, Va, Va);

    fn find(state: &mut Surfaces<'_>, (this, iid, out): Self::Args) -> Result<Found, Halt> {
        let draw = match state.table.kind(this.0)? {
            Kind::Direct3d { owner, version: _ } => *owner,
            Kind::Texture { .. } | Kind::Gamma { .. } | Kind::Device(_) | Kind::DrawFace { .. } | Kind::Surface(_) | Kind::SurfaceFace { .. } | Kind::Palette(_) | Kind::Clipper(_) | Kind::Device7(_) | Kind::VertexBuffer7(_) | Kind::DeviceFace { .. } | Kind::Viewport(_) | Kind::Material(_) | Kind::Light(_) | Kind::MaterialFace { .. } | Kind::ExecuteBuffer(_) => this.0,
        };
        let maker = state.table.draw_body(draw)?.maker;
        if out.get() == 0 {
            return Ok(Found::Done(E_INVALIDARG));
        }
        let wanted = iid_at(state, iid)?;
        let face = match (DrawVersion::of_iid(&wanted), Direct3dVersion::of_iid(&wanted, maker)) {
            (Some(version), _) => Face::Draw { core: state.table.core_of(draw), version },
            (None, Some(version)) => Face::Direct3d { draw, version },
            (None, None) => {
                state.put_words(out, &[0])?;
                return Ok(Found::Done(E_NOINTERFACE));
            }
        };
        Ok(Found::Lend(Lent { face, out, valid: None }))
    }
}

/// Direct3D 6 までの装置の GetDirect3D。最初の装置は面の持ち主の DirectDraw で作り、その IDirect3D を返す (guest/d3d1dev.golden)。
pub struct Direct3d;

impl Lending for Direct3d {
    type Args = (ComObject, Va);

    fn find(state: &mut Surfaces<'_>, (this, out): Self::Args) -> Result<Found, Halt> {
        let core = state.table.core_of(this.0);
        let device = state.table.any_device7(core)?;
        let (maker, first) = (device.d3d, matches!(device.early.as_ref().map(|early| early.edition), Some(Edition::First { .. })));
        if first {
            return Ok(Found::Lend(Lent { face: Face::Direct3d { draw: maker, version: Direct3dVersion::First }, out, valid: None }));
        }
        state.lend(out, ComObject(maker))?;
        Ok(Found::Done(DD_OK))
    }
}

/// DirectDraw と IDirect3D の QueryInterface の行。
pub type QueryInterface = LendFace<Draw>;
/// IDirect3DDevice3::GetDirect3D の行。
pub type GetDirect3d = LendFace<Direct3d>;
