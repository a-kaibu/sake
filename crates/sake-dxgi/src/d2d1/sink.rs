//! 道 (ID2D1PathGeometry) の口を開く方法と、口の方法が借りる状態。状態の規則は [`sake_vector::path`]。

use sake_d2d1_core::sink::{Paths, Sinks};
use super::D2d1;
use super::factory::refuse;
use super::figure::Outline;
use super::object::{Body, Object, create, given, stranger};
use super::scene::WRONG_STATE;
use super::path::Path;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use sake::win::step::Guest;

impl Paths for D2d1 {
    fn path(&self, at: u32) -> Option<&Path> {
        let Some(Object::Made(_, Body::Path(path, _))) = self.objects.kind_ref(at) else { return None };
        Some(path)
    }

    fn sink(&mut self, at: u32) -> Option<(&mut Path, &mut Outline)> {
        let Some(Object::Sink(path)) = self.objects.kind_ref(at) else { return None };
        let path = *path;
        let Some(Object::Made(_, Body::Path(path, outline))) = self.objects.kind_mut(path) else { return None };
        Some((path, outline))
    }
}

#[flux_rs::spec(fn(&mut Ctx<D2d1>) -> Sinks)]
pub(super) fn sinks<'a>(ctx: &'a mut Ctx<'_, '_, D2d1>) -> Sinks<'a> {
    let process = ctx.process();
    let (dll, _, _, env) = ctx.layers();
    Sinks { paths: dll, guest: Guest::new(env, process) }
}

/// ID2D1PathGeometry1::Open。
///
/// # 契約
/// - 拒む: 道のポインタでないか、NULL の出力先なら `End`
/// - 後: 初めてなら、道の参照を一つ持つ口を書いて S_OK。二度目からは (口を放しても閉じても) D2DERR_WRONG_STATE で、NULL を書く @test(sake::guests d2dfact::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn open(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1PathGeometry1::Open";
    given(API, &[out])?;
    let Some(Object::Made(_, Body::Path(path, _))) = ctx.dll_mut().objects.kind_mut(this.0) else { return Err(stranger(API)) };
    if path.open().is_err() {
        return refuse(ctx, API, out, WRONG_STATE);
    }
    let sink = create(ctx, API, Object::Sink(this.0))?;
    Ok(Reply::after(ctx.write_or_raise(out, &sink.to_le_bytes())?, Reply::Return(S_OK)))
}
