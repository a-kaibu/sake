//! 鎖の頼み ([`Screen`]) の運び方: 窓の見え方・裏の面を見せること・窓の寸法と、鎖と裏の面を置くこと。

use core::fmt::Debug;

use sake::end::End;
use sake::win::args::Hwnd;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_d3d11_core::faces::Face;
use sake_d3d11_core::lives::Id;
use sake_d3d11_core::object::Chain;
use sake_d3d11_core::object::chain::spec::flips;
use sake_d3d11_core::object::chain::{Screen, Seen};
use sake_d3d11_core::object::parts::Resource;
use sake_save::Save;

use super::Dxgi;
use super::needs::{self, WindowFace};
use super::object::{Kind, exchange, face, place};
use crate::d3d11::Kind as Child;
use crate::d3d11::bind::unbind;

/// 装置 `device` に鎖 `chain` と裏の面 `buffer` を置いて、鎖の面の番地を返す。鎖の工場は装置のアダプタの工場で、尋ねた工場ではない。
///
/// # 契約
/// - 拒む: 番号・参照の数・COM の区画が尽きれば `End`
/// - 後: 参照 1 の鎖の主な面の番地。順に入れ替える出し方の最初の鎖は最後のエラーを 0 にする @test(sake::guests dxgilegacy::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 置いた後で止まる
pub(crate) fn found_chain(ctx: &mut Ctx<'_, '_, Dxgi>, device: Id, chain: Box<Chain>, buffer: Box<Resource>) -> Result<u32, End> {
    let adapter = ctx.dll().parent(device)?;
    let factory = ctx.dll().parent(adapter)?;
    let effect = chain.desc[9];
    let id = place(ctx.dll_mut(), Kind::SwapChain(chain), vec![device, factory, factory], Vec::new())?;
    let buffer = place(ctx.dll_mut(), Kind::Child(Child::Resource(buffer)), vec![id], Vec::new())?;
    ctx.dll_mut().keep(id, buffer)?;
    ctx.dll_mut().retain(id)?;
    if flips(effect) && !ctx.dll().flipped {
        ctx.dll_mut().flipped = true;
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    face(ctx, id, Face::Main)
}

impl Carry<Dxgi> for Screen {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Dxgi>, keep: Keep<N>) -> Result<Carried<Seen, N>, End> {
        let seen = match self {
            Screen::Face(window) => match needs::window_face(ctx, Hwnd(window.0)) {
                Some(WindowFace::Hidden(size)) => Seen::Window { visible: false, size },
                Some(WindowFace::Shown(size)) => Seen::Window { visible: true, size },
                None => Seen::Missing,
            },
            Screen::Found { device, chain, buffer } => Seen::Done(found_chain(ctx, device, chain, buffer)?),
            Screen::Show { window, face } => {
                needs::show_on_window(ctx, Hwnd(window.0), *face)?;
                Seen::Done(0)
            }
            Screen::Resize { window, size } => return needs::resize_window(ctx, keep.api(), Hwnd(window.0), size).map(Carried::Later),
            Screen::Replace { chain, old, buffer } => {
                let new = place(ctx.dll_mut(), Kind::Child(Child::Resource(buffer)), vec![chain], Vec::new())?;
                unbind(ctx, old)?;
                exchange(ctx, chain, new)?;
                Seen::Done(0)
            }
        };
        Ok(Carried::Now(seen, keep))
    }

    fn received(_: Arrived<'_>) -> Result<Seen, End> {
        Err(state("鎖の頼みは後から届かない"))
    }
}
