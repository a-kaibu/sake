//! IDXGIDevice の残りの方法: 面を直に作る CreateSurface と、資源の居場所・手放し・取り戻し、仕事の終わりの知らせ。
//!
//! 実機 (guest/dxgiwork.golden・dxginotify.golden、CI の Windows): 資源はいつも共有のメモリに居る (DXGI_RESIDENCY は 2)。
//! 手放した資源の中身は取り戻すときに捨てられていない。手放し・取り戻しは、全ての資源が受けられるときだけ行う。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use sake::win::args::{ComObject, Param};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::handles::Handle;
use sake::win::ole32::com::S_OK;
use sake::win::state;

use super::cases::DxgiCase;
use super::needs::{self, Named};
use super::object::{Face, Id, Kind, face, put, put_words};
use super::{Dxgi, E_INVALIDARG, INVALID_CALL};
use crate::d3d11::Kind as Child;
use crate::d3d11::create::{code, settle};
use sake_d3d11_core::describe::plane;
use sake_d3d11_core::resource::{BIND_SHADER, BIND_TARGET, BIND_UNORDERED};

/// DXGI_USAGE_SHADER_INPUT。
const USE_SHADER: u32 = 0x10;
/// DXGI_USAGE_RENDER_TARGET_OUTPUT。
const USE_TARGET: u32 = 0x20;
/// DXGI_USAGE_BACK_BUFFER。
const USE_BACK_BUFFER: u32 = 0x40;
/// DXGI_USAGE_SHARED。
const USE_SHARED: u32 = 0x80;
/// DXGI_USAGE_READ_ONLY。
const USE_READ_ONLY: u32 = 0x100;
/// DXGI_USAGE_DISCARD_ON_PRESENT。
const USE_DISCARD: u32 = 0x200;
/// DXGI_USAGE_UNORDERED_ACCESS。
const USE_UNORDERED: u32 = 0x400;
/// DXGI_RESIDENCY_RESIDENT_IN_SHARED_MEMORY。
const SHARED_MEMORY: u32 = 2;

/// DXGI_USAGE の語から決まる結び先の旗。
///
/// # 契約
/// - 拒む: BACK_BUFFER と DISCARD_ON_PRESENT は E_INVALIDARG、測っていない旗は `None`
/// - 後: シェーダの入力・描く先・順番の無いアクセスの結び先の和 @test(sake::guests dxgiwork::the_default_host_matches_windows)
const fn surface_bind(usage: u32) -> Option<Result<u32, u32>> {
    let known = USE_SHADER | USE_TARGET | USE_BACK_BUFFER | USE_SHARED | USE_READ_ONLY | USE_DISCARD | USE_UNORDERED;
    if usage & !known != 0 {
        return None;
    }
    if usage & (USE_BACK_BUFFER | USE_DISCARD) != 0 {
        return Some(Err(E_INVALIDARG));
    }
    let shader = if usage & USE_SHADER == 0 { 0 } else { BIND_SHADER };
    let target = if usage & USE_TARGET == 0 { 0 } else { BIND_TARGET };
    let unordered = if usage & USE_UNORDERED == 0 { 0 } else { BIND_UNORDERED };
    let bind = shader | target | unordered;
    Some(Ok(bind))
}

/// IDXGIDevice::CreateSurface。
///
/// # 契約
/// - 拒む: 装置でない、中身のある共有の指定、測っていない使い道や形、読み書きできない番地なら `End`
/// - 後: 共有の指定が空なら最後のエラーを ERROR_MOD_NOT_FOUND にして DXGI_ERROR_INVALID_CALL。誤った説明や使い道は E_INVALIDARG。他は `count` 個の新しいテクスチャの IDXGISurface を並べて S_OK。作らなければ出力先に触らない @test(sake::guests dxgiwork::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Param, Param, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_surface(ctx: &mut Ctx<'_, '_, Dxgi>, (this, desc, count, usage, shared, out): (ComObject, Va, Param, Param, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDXGIDevice::CreateSurface";
    let device = ctx.dll().device(API, this.0)?.0;
    if shared.get() != 0 {
        let handle: u32 = abi::read_value(ctx.process(), ctx.env(), shared).or_unsupported(API, DxgiCase::BadPointer)?;
        if handle != 0 {
            return Err(unsupported(API, DxgiCase::SharedSurface));
        }
        ctx.set_last_error(WinError::MOD_NOT_FOUND)?;
        return Ok(Reply::Return(INVALID_CALL));
    }
    let [width, height, format, samples, quality]: [u32; 5] = abi::read_value(ctx.process(), ctx.env(), desc).or_unsupported(API, DxgiCase::BadPointer)?;
    let bind = match surface_bind(usage.0).ok_or(unsupported(API, DxgiCase::SurfaceUsage))? {
        Ok(bind) => bind,
        Err(code) => return Ok(Reply::Return(code)),
    };
    let words = [width, height, 1, 1, format, samples, quality, 0, bind, 0, 0];
    if let Err(refused) = plane(words) {
        return Ok(Reply::Return(code(API, refused)?));
    }
    for slot in 0..count.0 {
        let resource = plane(words).map_err(|_| state("確かめた面の説明が拒まれた"))?;
        let main = settle(ctx, device, resource)?.ok_or(unsupported(API, DxgiCase::SurfaceMemory))?;
        let id = ctx.dll().id(API, main)?;
        let surface = face(ctx, id, Face::DxgiSurface)?;
        let at = slot.checked_mul(4).and_then(|offset| out.get().checked_add(offset)).ok_or(unsupported(API, DxgiCase::BadPointer))?;
        put(ctx, API, at, &surface.to_le_bytes())?;
    }
    Ok(Reply::Return(S_OK))
}

/// ゲストの並び `list` の `count` 個の資源の番号。
///
/// # 契約
/// - 拒む: 装置の子の資源でないポインタ、読めない番地なら `End`
/// - 後: 並びの順の番号 @test(sake::guests dxgiwork::the_default_host_matches_windows)
/// - 失敗: ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Va, u32) -> Result<Vec<Id>, End>)]
fn resources(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, list: Va, count: u32) -> Result<Vec<Id>, End> {
    let mut ids = Vec::new();
    for slot in 0..count {
        let at = slot.checked_mul(4).and_then(|offset| list.get().checked_add(offset)).ok_or(unsupported(api, DxgiCase::BadPointer))?;
        let pointer: u32 = abi::read_value(ctx.process(), ctx.env(), Va::new(at)).or_unsupported(api, DxgiCase::BadPointer)?;
        let id = ctx.dll().id(api, pointer)?;
        let Kind::Child(Child::Resource(_)) = ctx.dll().object(id)?.kind else {
            return Err(unsupported(api, DxgiCase::NotResource));
        };
        ids.push(id);
    }
    Ok(ids)
}

impl Dxgi {
    /// `ids` が全て `offered` と同じ状態なら逆にする。違うものがあれば何も変えずに偽。
    ///
    /// # 契約
    /// - 拒む: 無いオブジェクトなら `End`
    /// - 後: 真なら全てが `!offered` @test(sake::guests dxginotify::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 無いオブジェクトで途中で止まる
    fn flip_offered(&mut self, ids: &[Id], offered: bool) -> Result<bool, End> {
        for id in ids {
            if self.object(*id)?.offered != offered {
                return Ok(false);
            }
        }
        for id in ids {
            self.object_mut(*id)?.offered = !offered;
        }
        Ok(true)
    }
}

/// IDXGIDevice::QueryResourceResidency。
///
/// # 契約
/// - 拒む: 装置でない、資源でないポインタ、読み書きできない番地なら `End`
/// - 後: 並びか出力先が NULL なら E_INVALIDARG。他は資源の数だけ DXGI_RESIDENCY_RESIDENT_IN_SHARED_MEMORY を書いて S_OK @test(sake::guests dxgiwork::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va, Param)) -> Result<Reply, End>)]
pub(super) fn query_residency(ctx: &mut Ctx<'_, '_, Dxgi>, (this, list, out, count): (ComObject, Va, Va, Param)) -> Result<Reply, End> {
    const API: &str = "IDXGIDevice::QueryResourceResidency";
    ctx.dll().device(API, this.0)?;
    if list.get() == 0 || out.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let ids = resources(ctx, API, list, count.0)?;
    put_words(ctx, API, out, ids.iter().map(|_| SHARED_MEMORY))?;
    Ok(Reply::Return(S_OK))
}

/// IDXGIDevice2::OfferResources。
///
/// # 契約
/// - 拒む: 装置でない、資源でないポインタ、読めない番地なら `End`
/// - 後: 順が 1 から 3 の外か、並びが NULL で数が 0 でないか、手放したままの資源があれば E_INVALIDARG で何も変えない。他は全てを手放して S_OK @test(sake::guests dxgiwork::the_default_host_matches_windows) @test(sake::guests dxginotify::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Param, Va, Param)) -> Result<Reply, End>)]
pub(super) fn offer_resources(ctx: &mut Ctx<'_, '_, Dxgi>, (this, count, list, priority): (ComObject, Param, Va, Param)) -> Result<Reply, End> {
    const API: &str = "IDXGIDevice2::OfferResources";
    ctx.dll().device(API, this.0)?;
    if !(1..=3).contains(&priority.0) || (list.get() == 0 && count.0 != 0) {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let ids = resources(ctx, API, list, count.0)?;
    let done = ctx.dll_mut().flip_offered(&ids, false)?;
    Ok(Reply::Return(if done { S_OK } else { E_INVALIDARG }))
}

/// IDXGIDevice2::ReclaimResources。
///
/// # 契約
/// - 拒む: 装置でない、資源でないポインタ、読み書きできない番地、数が 0 なら `End`
/// - 後: 並びが NULL か、手放していない資源があれば E_INVALIDARG で何も変えない。他は全てを取り戻し、出力先があれば資源ごとに FALSE (捨てていない) を書いて S_OK @test(sake::guests dxgiwork::the_default_host_matches_windows) @test(sake::guests dxginotify::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 取り戻した後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Param, Va, Va)) -> Result<Reply, End>)]
pub(super) fn reclaim_resources(ctx: &mut Ctx<'_, '_, Dxgi>, (this, count, list, discarded): (ComObject, Param, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDXGIDevice2::ReclaimResources";
    ctx.dll().device(API, this.0)?;
    if list.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if count.0 == 0 {
        return Err(unsupported(API, DxgiCase::ReclaimNothing));
    }
    let ids = resources(ctx, API, list, count.0)?;
    if !ctx.dll_mut().flip_offered(&ids, true)? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if discarded.get() != 0 {
        put_words(ctx, API, discarded, ids.iter().map(|_| 0))?;
    }
    Ok(Reply::Return(S_OK))
}

/// IDXGIDevice2::EnqueueSetEvent。
///
/// sake の描画は呼んだ時に終わるので、イベントはすぐに立つ。
///
/// # 契約
/// - 拒む: 装置でない、イベントでない物のハンドルなら `End`
/// - 後: ハンドルが NULL か開いていなければ E_INVALIDARG。他はイベントを立てて S_OK @test(sake::guests dxgiwork::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Handle)) -> Result<Reply, End>)]
pub(super) fn enqueue_set_event(ctx: &mut Ctx<'_, '_, Dxgi>, (this, event): (ComObject, Handle)) -> Result<Reply, End> {
    const API: &str = "IDXGIDevice2::EnqueueSetEvent";
    ctx.dll().device(API, this.0)?;
    let object = match needs::named(ctx, event) {
        Named::Event(object) => object,
        Named::Other => return Err(unsupported(API, DxgiCase::EventHandle)),
        Named::Nothing => return Ok(Reply::Return(E_INVALIDARG)),
    };
    needs::raise(ctx, object)?;
    Ok(Reply::Return(S_OK))
}

#[cfg(test)]
mod tests {
    use super::surface_bind;
    use proptest::prelude::*;

    proptest! {
        /// 受ける使い道の結び先は、旗ごとの結び先の和。
        #[test]
        fn surface_binds_add_up(first in 0u32..0x800, second in 0u32..0x800) {
            let (both, one, other) = (surface_bind(first | second), surface_bind(first), surface_bind(second));
            if let (Some(Ok(one)), Some(Ok(other))) = (one, other) {
                prop_assert_eq!(both, Some(Ok(one | other)));
            }
        }
    }
}
