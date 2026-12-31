//! IDXGISwapChain::GetBuffer。

use sake_winapi::args::{ComObject, Index};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::counting::{Querying, answered, hand};
use super::Unknown;
use crate::cases::D3d11CoreCase;
use crate::object::Kind;
use crate::object::lookup::object_of;
use crate::object::making::Making;
use crate::object::resources::found;

/// DXGI_ERROR_INVALID_CALL。
const INVALID_CALL: u32 = 0x887A_0001;

/// IDXGISwapChain::GetBuffer — 0 番の裏の面の、`iid` に答える面を書く。
///
/// # 契約
/// - 拒む: 鎖でない、二枚目からの裏の面、測っていない IID、書けない出力先
/// - 後: 0 番は裏の面の面で S_OK。答えなければ E_NOINTERFACE、番号が数より大きければ DXGI_ERROR_INVALID_CALL で、どちらも NULL を書く @test(sake_d3d11_core::object::unknown::tests::only_the_first_back_buffer_is_given) @test(sake::guests d3d11swap::the_default_host_matches_windows)
pub struct GetSwapChainBuffer;

impl Operation for GetSwapChainBuffer {
    type Args = (ComObject, Index, Va, Va);
    type State<'a> = Unknown<'a>;
    type Ask = Making;
    type Next = Querying;

    fn start(mut unknown: Unknown<'_>, (this, index, iid, out): Self::Args) -> Result<Step<Making, Querying>, Halt> {
        let (id, _) = found(unknown.objects, this)?;
        let object = object_of(unknown.objects, id)?;
        let Kind::SwapChain(chain) = &object.kind else { return Err(Halt::Refused(D3d11CoreCase::NotChain.into())) };
        let [.., buffers, _, _, _, _] = chain.desc;
        if index.0 >= buffers {
            unknown.guest.write(out, &0u32.to_le_bytes())?;
            return Ok(Step::Done(Answer::new(INVALID_CALL)));
        }
        if index.0 != 0 {
            return Err(Halt::Refused(D3d11CoreCase::LaterBuffer.into()));
        }
        let buffer = object.held().first().copied().ok_or_else(|| crate::object::lookup::missing("鎖の裏の面が無い"))?;
        hand(unknown, buffer, iid, out)
    }

    fn resume(unknown: Unknown<'_>, next: Querying, address: u32) -> Result<Step<Making, Querying>, Halt> {
        answered(unknown, next, address)
    }
}
