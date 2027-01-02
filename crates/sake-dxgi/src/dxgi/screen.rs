//! 鎖の頼み ([`Screen`]) の運び方: 窓の見え方・裏の面を見せること・窓の寸法と、鎖と裏の面を置くこと。

use core::fmt::Debug;

use sake::end::End;
use sake::win::args::Hwnd;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_d3d11_core::faces::Face;
use sake_d3d11_core::lives::Id;
use sake_d3d11_core::object::Chain;
use sake_d3d11_core::object::chain::spec::flips;
use sake_d3d11_core::object::chain::{Opening, Screen, Seen};
use sake_d3d11_core::object::chain::fullscreen::Entry;
use sake_d3d11_core::object::device::Device;
use sake_d3d11_core::watches::Watches;
use super::SOFTWARE_ADAPTER;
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
fn found_chain(ctx: &mut Ctx<'_, '_, Dxgi>, device: Id, chain: Box<Chain>, buffer: Box<Resource>) -> Result<u32, End> {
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

/// 装置と直ちの文脈を置く (参照はまだ持たせない)。アダプタが無ければソフトウェアの描画器を新しい工場の下に置く。
///
/// # 契約
/// - 拒む: 番号が尽きれば `End`
/// - 後: 装置の番号と、装置が内に持つ直ちの文脈の番号 @test(sake::guests d3d10make::the_default_host_matches_windows) @test(sake::guests d3d11device::the_default_host_matches_windows)
fn born(ctx: &mut Ctx<'_, '_, Dxgi>, adapter: Option<Id>, device: Device) -> Result<(Id, Id), End> {
    let owner = match adapter {
        None => {
            let factory = place(ctx.dll_mut(), Kind::Factory { first: true, watches: Watches::default() }, Vec::new(), Vec::new())?;
            place(ctx.dll_mut(), Kind::Adapter { index: SOFTWARE_ADAPTER, watches: sake_d3d11_core::watches::Watches::default() }, vec![factory], Vec::new())?
        }
        Some(adapter) => adapter,
    };
    let ten = device.is_ten();
    let made = place(ctx.dll_mut(), Kind::Device(Box::new(device)), vec![owner], Vec::new())?;
    let child = place(ctx.dll_mut(), Kind::Child(Child::Context(Box::default())), vec![made], Vec::new())?;
    ctx.dll_mut().keep(made, child)?;
    if ten {
        // ID3D11DeviceContext として渡す方は、D3D10 の方法の使う文脈と別。
        let detached = place(ctx.dll_mut(), Kind::Child(Child::Context(Box::default())), vec![made], Vec::new())?;
        ctx.dll_mut().keep(made, detached)?;
    }
    Ok((made, child))
}

/// 装置を置き、求められた面を見せる。
///
/// # 契約
/// - 拒む: 番号・参照の数・COM の区画が尽きれば `End`
/// - 後: 装置・直ちの文脈・鎖の番地 (見せなければ 0)。鎖があれば装置の参照は鎖の分も持つ @test(sake::guests d3d11device::the_default_host_matches_windows) @test(sake::guests dxgilegacy::the_default_host_matches_windows) @test(sake::guests d3d10chain::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 置いた後で止まる
fn open(ctx: &mut Ctx<'_, '_, Dxgi>, asked: Opening) -> Result<Seen, End> {
    let (made, child) = born(ctx, asked.adapter, asked.device)?;
    if asked.context {
        ctx.dll_mut().retain(child)?;
    }
    if asked.face.is_some() {
        ctx.dll_mut().retain(made)?;
    }
    if asked.mark {
        ctx.mark(sake::win::companions::Deed::Device);
    }
    let chain = match asked.chain {
        Some((chain, buffer)) => found_chain(ctx, made, chain, buffer)?,
        None => 0,
    };
    let device = match asked.face {
        Some(shown) => face(ctx, made, shown)?,
        None => 0,
    };
    let context = if asked.context { face(ctx, child, Face::Main)? } else { 0 };
    Ok(Seen::Opened { device, context, chain })
}

impl Carry<Dxgi> for Screen {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Dxgi>, keep: Keep<N>) -> Result<Carried<Seen, N>, End> {
        let seen = match self {
            Screen::Face(window) => match needs::window_face(ctx, Hwnd(window.0)) {
                Some(WindowFace::Hidden(size)) => Seen::Window { visible: false, size },
                Some(WindowFace::Shown(size)) => Seen::Window { visible: true, size },
                None => Seen::Missing,
            },
            Screen::Open(asked) => open(ctx, *asked)?,
            Screen::Found { device, chain, buffer } => Seen::Done(found_chain(ctx, device, chain, buffer)?),
            Screen::Wait(wait) => {
                return Ok(match Carry::<Dxgi>::carry(wait, ctx, keep)? {
                    Carried::Now(_, keep) => Carried::Now(Seen::Done(0), keep),
                    Carried::Later(reply) => Carried::Later(reply),
                });
            }
            Screen::Show { window, face } => {
                needs::show_on_window(ctx, Hwnd(window.0), *face)?;
                Seen::Done(0)
            }
            Screen::Shape(window) => match needs::window_shape(ctx, Hwnd(window.0)) {
                Some(shape) => Seen::Shape(shape),
                None => Seen::Missing,
            },
            Screen::Enter(window, entry) => return needs::screen_entry(ctx, "sake::Occupy", vec![window.0, u32::from(entry == Entry::Opened)], keep).map(Carried::Later),
            Screen::Display => {
                let (width, height) = needs::screen(ctx).size();
                Seen::Window { visible: true, size: [width, height] }
            }
            Screen::Leave { window, restore } => {
                let [x, y, width, height] = restore.rect.map(i32::cast_unsigned);
                let args = vec![window.0, restore.style, restore.ex_style, x, y, width, height];
                return needs::screen_entry(ctx, "sake::Vacate", args, keep).map(Carried::Later);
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

    /// 後から届くのは、待ち ([`Screen::Wait`]) の解けた知らせと、全画面の切り替えの戻り。
    fn received(arrived: Arrived<'_>) -> Result<Seen, End> {
        match arrived {
            Arrived::Woken(_) => Ok(Seen::Done(0)),
            Arrived::Returned(..) | Arrived::Long(..) | Arrived::Whole(_) => arrived.result().map(Seen::Done),
        }
    }
}
