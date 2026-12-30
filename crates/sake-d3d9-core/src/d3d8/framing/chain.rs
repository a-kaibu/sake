//! IDirect3DDevice8::CreateAdditionalSwapChain。

use core::marker::PhantomData;

use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{Framing, Next, Request, Stepped, advance, invalid, put_count, refuse, surfaces, words};
use crate::common::D3D_OK;
use crate::d3d8::cases::D3d8Case;
use crate::d3d8::equipment::{Framed, equipment};
use crate::d3d8::settle::{Frame, Purpose, Verdict, settle};
use crate::d3d8::words::write_words;

/// IDirect3DDevice8::CreateAdditionalSwapChain。
pub struct CreateSwapChain<K>(PhantomData<K>);

impl<K: Framed + 'static> Operation for CreateSwapChain<K> {
    type Args = (ComObject, Va, Va);
    type State<'a> = Framing<'a, K>;
    type Ask = Request;
    type Next = Next;

    /// IDirect3DDevice8::CreateAdditionalSwapChain。
    ///
    /// # 契約
    /// - 拒む: IDirect3DDevice8 でない、測っていない頼み、窓が無い、読めない引数、書けない出力先なら止まる
    /// - 後: 裏の面の数を書き戻し、スワップチェーンを書いて D3D_OK。拒む頼みは NULL を書いて INVALIDCALL @test(super::tests::an_additional_chain_is_linked) @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
    /// - 失敗: 変えうる objects — 面を作った後で止まる
    fn start(state: Framing<'_, K>, (this, present, out): (ComObject, Va, Va)) -> Stepped {
        let mut state = state;
        let focus = equipment(state.objects, this.0)?.chain.window;
        let asked = words(&mut state.guest, present)?;
        let frame = match settle(state.tables, asked, Purpose::Chain).map_err(|case| Halt::Refused(case.into()))? {
            Verdict::Accepted(frame) => frame,
            Verdict::Refused | Verdict::Unmoded => {
                refuse(&mut state.guest, None, present, out)?;
                return Ok(Step::Done(invalid()));
            }
            Verdict::Corrected(count) => {
                refuse(&mut state.guest, Some(count), present, out)?;
                return Ok(Step::Done(invalid()));
            }
        };
        let (layout, _) = surfaces(state.windows, focus, frame)?;
        Ok(Step::Ask(Request::Surfaces { device: this.0, list: layout.surfaces }, Next::Lining { device: this.0, frame, present, out }))
    }

    fn resume(state: Framing<'_, K>, next: Next, made: Vec<u32>) -> Stepped {
        advance(state, next, made)
    }
}

/// 作った面 `made` のスワップチェーンを作る頼み。
pub(super) fn lined<K: Framed>(state: Framing<'_, K>, (device, frame): (u32, Frame), (present, out): (Va, Va), made: &[u32]) -> Stepped {
    let focus = state.objects.get(&device).and_then(|object| object.kind.equipment()).map(|found| found.chain.window).ok_or_else(|| Halt::Refused(D3d8Case::NotDirect3dObject.into()))?;
    let (layout, window) = surfaces(state.windows, focus, frame)?;
    let assembled = layout.assemble(made, Frame { window, ..frame }).ok_or_else(|| Halt::Refused(D3d8Case::NotDirect3dObject.into()))?;
    Ok(Step::Ask(Request::Chain { device, chain: assembled.chain }, Next::Linking { frame, present, out }))
}

/// 作ったスワップチェーン `made` を書いて終える。
pub(super) fn linked<K: Framed>(mut state: Framing<'_, K>, frame: Frame, (present, out): (Va, Va), made: u32) -> Stepped {
    put_count(&mut state.guest, present, frame.count)?;
    write_words(&mut state.guest, out, &[made])?;
    Ok(Step::Done(Answer::new(D3D_OK)))
}
