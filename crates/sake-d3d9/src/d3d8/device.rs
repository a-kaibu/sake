//! 装置を作る・作り直す方法 ([`sake_d3d9_core::d3d8::framing`]) と、装置の問い合わせに貸す状態と、頼みの運び方。
//!
//! D3DCAPS8 は振る舞いの旗で変わる ([`super::adapter::TABLES`])。画面と窓は user32 の持ち物で、切り替えは user32 の入口を呼ぶ。

use core::fmt::Debug;

use sake::end::End;
use sake::win::Reply;
use sake::win::api::Dll;
use sake::win::callback::{Arg, Callback};
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_d3d9_core::d3d8::create::Storage;
use sake_d3d9_core::d3d8::equipment::Device;
use sake_d3d9_core::d3d8::framing::{Framing, Request};
use sake_d3d9_core::d3d8::held::Queried;
use sake_d3d9_core::d3d8::switch::ScreenCall;
use sake_save::Save;

use super::D3d8;
use super::adapter::TABLES;
use super::image::Image;
use super::object::{Kind, new_object, pin};
use super::surface::guest_image;
use crate::counts::clean;

/// 今の画面の大きさ。
///
/// # 契約
/// - 後: ホストの画面の大きさ @test(sake::guests d3d8full::the_default_host_matches_windows)
const fn screen_size(ctx: &Ctx<'_, '_, D3d8>) -> [u32; 2] {
    let sake_raster::geom::Size { width, height } = ctx.under().user.desktop.screen().size();
    [width.cast_unsigned(), height.cast_unsigned()]
}

/// 今の画面の表示の形 (幅・高さ・更新の速さ・形式)。
///
/// # 契約
/// - 後: 今の画面の大きさの 表の表示モード @test(sake::guests d3d8full::the_default_host_matches_windows)
pub(super) const fn display_mode(ctx: &Ctx<'_, '_, D3d8>) -> [u32; 4] {
    let [width, height] = screen_size(ctx);
    let [_, _, rate, format] = TABLES.display_mode;
    [width, height, rate, format]
}

/// 装置の問い合わせ ([`sake_d3d9_core::d3d8::held`]) の借りる状態。
pub(super) fn queried<'a>(ctx: &'a mut Ctx<'_, '_, D3d8>) -> Queried<'a, Kind> {
    let shown = display_mode(ctx);
    let process = ctx.process();
    let (d3d, _, _, env) = ctx.layers();
    Queried { objects: &mut d3d.objects, tables: &TABLES, shown, guest: Guest::new(env, process) }
}

/// 装置を作る方法の借りる状態。
pub(super) fn framing<'a>(ctx: &'a mut Ctx<'_, '_, D3d8>) -> Framing<'a, Kind> {
    let screen = screen_size(ctx);
    let process = ctx.process();
    let (d3d, desk, _, env) = ctx.layers();
    Framing { objects: &mut d3d.objects, full: &mut d3d.full, windows: &desk.user.windows, tables: &TABLES, screen, guest: Guest::new(env, process) }
}

/// user32 の入口の名前と引数。
fn entry(call: ScreenCall) -> (&'static str, Vec<u32>) {
    match call {
        ScreenCall::Uncover { window, style, ex_style } => ("sake::Uncover", vec![window, style, ex_style]),
        ScreenCall::Mode { width, height } => ("sake::ScreenMode", vec![width, height]),
        ScreenCall::Cover { window } => ("sake::Cover", vec![window]),
    }
}

/// 画面の切り替えの呼び出し `call` を始め、戻ったら `keep` の続きをする。
///
/// # 契約
/// - 拒む: user32 の入口を呼べなければ `End`
/// - 後: 入口の呼び出し @test(sake::guests d3d8full::the_default_host_matches_windows)
pub(super) fn switch<N: Save + Clone + Debug + 'static>(ctx: &mut Ctx<'_, '_, D3d8>, call: ScreenCall, keep: Keep<N>) -> Result<Reply, End> {
    let (name, args) = entry(call);
    let target = ctx.entry_address(Dll::User32, name)?;
    Ok(Reply::Call(Callback { target, args: args.into_iter().map(Arg::Value).collect(), then: keep.then() }))
}

/// 装置と共にある、参照 0 で留めが一つの面を作る。
fn surface(ctx: &mut Ctx<'_, '_, D3d8>, device: u32, image: Image) -> Result<u32, End> {
    let made = new_object(ctx, 0, Some(device), Kind::Surface(image))?;
    pin(ctx.dll_mut(), "Direct3DCreate8", made)?;
    Ok(made)
}

impl Carry<D3d8> for Request {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D3d8>, keep: Keep<N>) -> Result<Carried<Vec<u32>, N>, End> {
        let made = match self {
            Request::Call(call) => return Ok(Carried::Later(switch(ctx, call, keep)?)),
            Request::Device { factory, creation } => vec![new_object(ctx, 1, Some(factory), Kind::Device(Box::new(Device::of(factory, creation))))?],
            Request::Surfaces { device, list } => {
                let mut made = Vec::with_capacity(list.len());
                for (shape, storage) in list {
                    let image = match storage {
                        Storage::Guest => guest_image(ctx, shape)?,
                        Storage::Hosted => Image::hosted(shape)?,
                        Storage::Depth => Image::buried(shape)?,
                    };
                    made.push(surface(ctx, device, image)?);
                }
                made
            }
            Request::Chain { device, chain } => vec![new_object(ctx, 1, Some(device), Kind::Chain(chain))?],
            Request::SinglePrecision => {
                super::needs::use_single_precision(ctx)?;
                Vec::new()
            }
            Request::Reclaim(cleanup) => {
                clean(ctx, cleanup)?;
                Vec::new()
            }
        };
        Ok(Carried::Now(made, keep))
    }

    fn received(arrived: Arrived<'_>) -> Result<Vec<u32>, End> {
        Ok(vec![arrived.result()?])
    }
}
