//! IDirect3DDevice8::Reset。

use core::marker::PhantomData;

use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{Built, Framing, Job, Next, Request, Stepped, advance, covering, invalid, put_count, put_format, switching, words};
use crate::common::table::Table;
use crate::d3d8::cases::D3d8Case;
use crate::d3d8::chain::DEVICELOST;
use crate::d3d8::equipment::{Framed, equipment, strip};
use crate::d3d8::lock::Latching;
use crate::d3d8::release::Full;
use crate::d3d8::settle::{Frame, PRESENT, Purpose, Verdict, settle};
use crate::d3d8::switch::Switch;
use crate::d3d8::video;

fn refused(case: D3d8Case) -> Halt {
    Halt::Refused(case.into())
}

/// 頼み `frame` の Reset の前に、アプリの持つ物を確かめる。裏の面・深度の面・スワップチェーンを持っていれば止まり (実機の中が壊れる)、
/// DEFAULT の物を持っていれば真。
fn held<K: Framed>(objects: &mut Table<K>, this: u32) -> Result<bool, Halt> {
    let device = equipment(objects, this)?;
    let surfaces: Vec<u32> = device.chain.backs.iter().copied().chain(device.auto_depth).collect();
    if surfaces.iter().any(|surface| objects.get(surface).is_some_and(crate::common::table::Object::is_held)) {
        return Err(refused(D3d8Case::HeldBackBuffer));
    }
    let owned = |found: fn(&K) -> bool| objects.values().any(|object| object.owner == Some(this) && object.is_held() && found(&object.kind));
    if owned(|kind| kind.swap_chain().is_some()) {
        return Err(refused(D3d8Case::HeldBackBuffer));
    }
    Ok(owned(Framed::volatile))
}

/// 拒む Reset の、答えの HRESULT と、書き戻す裏の面の数。
type Refusal = (u32, Option<u32>);

/// 頼みの語 `asked` の Reset の答え。
fn decide<K: Framed>(state: &mut Framing<'_, K>, this: u32, asked: [u32; PRESENT]) -> Result<Result<Frame, Refusal>, Halt> {
    match settle(state.tables, asked, Purpose::Reset).map_err(refused)? {
        Verdict::Refused => Ok(Err((invalid().value, None))),
        Verdict::Corrected(count) => Ok(Err((invalid().value, Some(count)))),
        Verdict::Unmoded => Err(refused(D3d8Case::FullScreen)),
        Verdict::Accepted(frame) => Ok(if held(state.objects, this)? { Err((DEVICELOST, None)) } else { Ok(frame) }),
    }
}

/// 前の面を外して、返すものを返す頼み。
pub(super) fn stripping<K: Framed>(state: Framing<'_, K>, cover: Option<Full>, built: Built) -> Stepped {
    match cover {
        Some(full) => state.full.insert(built.device, full),
        None => state.full.remove(&built.device),
    };
    let (kept, freed) = strip(state.objects, built.device)?;
    Ok(Step::Ask(Request::Reclaim(freed), Next::Stripping(built, kept)))
}

/// IDirect3DDevice8::Reset。
pub struct Reset<K>(PhantomData<K>);

impl<K: Framed + Latching + 'static> Operation for Reset<K> {
    type Args = (ComObject, Va);
    type State<'a> = Framing<'a, K>;
    type Ask = Request;
    type Next = Next;

    /// IDirect3DDevice8::Reset。
    ///
    /// # 契約
    /// - 拒む: IDirect3DDevice8 でない、測っていない頼み、裏の面かスワップチェーンを持ったまま、窓が無い、読めない引数なら止まる
    /// - 後: 面を作り直し、残る他の状態を初めの値に戻し、状態の塊と MANAGED のテクスチャの描画の写しを捨てて D3D_OK。最後のエラーは変えない。拒む頼みは裏の面の数を直して INVALIDCALL、DEFAULT の資源を持っていれば D3DERR_DEVICELOST で、装置は D3DERR_DEVICENOTRESET になる @test(super::tests::a_reset_with_held_resources_loses_the_device) @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8managed2::the_default_host_matches_windows)
    /// - 失敗: 変えうる objects — 前の面を消した後で止まる
    fn start(state: Framing<'_, K>, (this, present): (ComObject, Va)) -> Stepped {
        let mut state = state;
        equipment(state.objects, this.0)?;
        let asked = words(&mut state.guest, present)?;
        let verdict = settle(state.tables, asked, Purpose::Reset).map_err(refused)?;
        put_format(&mut state.guest, present, asked, verdict)?;
        let frame = match decide(&mut state, this.0, asked)? {
            Ok(frame) => frame,
            Err((answer, count)) => {
                equipment(state.objects, this.0)?.lost = true;
                if let Some(count) = count {
                    put_count(&mut state.guest, present, count)?;
                }
                return Ok(Step::Done(Answer::new(answer)));
            }
        };
        video::forget_all(state.objects, this.0)?;
        let current = state.full.get(&this.0).copied();
        let switch = if frame.full {
            let chain_window = equipment(state.objects, this.0)?.chain.window;
            let window = if frame.window == 0 { chain_window } else { frame.window };
            let cover = covering(state.windows, state.screen, window, current)?;
            Switch::new(current, Some([frame.width, frame.height]), Some(cover))
        } else {
            Switch::new(current, current.map(|full| full.home), None)
        };
        switching(state, switch, Job::Reset { device: this.0, frame, present })
    }

    fn resume(state: Framing<'_, K>, next: Next, made: Vec<u32>) -> Stepped {
        advance(state, next, made)
    }
}
