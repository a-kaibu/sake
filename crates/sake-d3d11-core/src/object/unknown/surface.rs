//! IDXGISurface2::GetResource。

use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Halt, Operation, Step};

use super::counting::{Querying, answered, hand};
use super::Unknown;
use crate::object::making::Making;
use crate::object::resources::backed;

/// 面の番地の後に番を書く続き。
#[derive(Clone, Debug, Save)]
pub struct Surfaced {
    /// 面を書く続き。
    querying: Querying,
    /// 番の置き場。
    index: Va,
}

/// 一歩。
type Shown = Result<Step<Making, Surfaced>, Halt>;

/// IDXGISurface2::GetResource — 面の資源の、`iid` に答える面と、面の番を書く。
///
/// # 契約
/// - 拒む: 資源でない、測っていない IID、書けない出力先
/// - 後: 答えれば番 0 を書いて S_OK。答えない IID は番を書かず、NULL を書いて E_NOINTERFACE @test(sake_d3d11_core::object::unknown::tests::a_surface_gives_its_resource) @test(sake::guests dxgisurface::the_default_host_matches_windows)
pub struct GetSurfaceResource;

impl Operation for GetSurfaceResource {
    type Args = (ComObject, Va, Va, Va);
    type State<'a> = Unknown<'a>;
    type Ask = Making;
    type Next = Surfaced;

    fn start(unknown: Unknown<'_>, (this, iid, out, index): Self::Args) -> Shown {
        let (id, _) = backed(unknown.objects, this)?;
        Ok(match hand(unknown, id, iid, out)? {
            Step::Done(answer) => Step::Done(answer),
            Step::Ask(making, querying) => Step::Ask(making, Surfaced { querying, index }),
        })
    }

    fn resume(mut unknown: Unknown<'_>, next: Surfaced, address: u32) -> Shown {
        let index = next.index;
        let done = answered(Unknown { objects: unknown.objects, farewells: unknown.farewells, guest: unknown.guest.reborrow() }, next.querying, address)?;
        unknown.guest.write(index, &0u32.to_le_bytes())?;
        Ok(match done {
            Step::Done(answer) => Step::Done(answer),
            Step::Ask(making, querying) => Step::Ask(making, Surfaced { querying, index }),
        })
    }
}
