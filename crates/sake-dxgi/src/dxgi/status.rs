//! IDXGIFactory の残りの方法: 画面の状態 (立体表示・隠れ) の知らせの登録と、ソフトウェアのアダプタ・共有の資源の問い合わせ。
//!
//! 実機 (guest/dxgimore.golden・dxginotify.golden、CI の Windows): 知らせは登録した時に一度届く (イベントは立ち、窓には渡した
//! メッセージが wParam・lParam とも 0 で積まれる)。登録の番号は工場と知らせの種類ごとに 1 からの空いた一番小さい数。
//! 同じ窓か同じイベントの二度目の登録は DXGI_ERROR_INVALID_CALL。

use std::collections::BTreeMap;

use sake_save::Save;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{ComObject, Hwnd, Param};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::handles::Handle;
use sake::win::ole32::com::S_OK;
use sake::win::state;

use super::cases::DxgiCase;
use super::needs::{self, Named};
use super::object::{Kind, put, put_words};
use sake_d3d11_core::lives::Id;
use super::{Dxgi, INVALID_CALL};

/// GetSharedResourceAdapterLuid が、共有のハンドルでない値に答える値。
const NOT_SHARED: u32 = 0x8876_0873;

/// 知らせの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Watch {
    /// 立体表示の状態。
    Stereo,
    /// 画面が隠れた状態。
    Occlusion,
}

/// 知らせの届け先。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Target {
    /// 窓へメッセージを積む。
    #[save(1)]
    Window(#[save(1)] u32),
    /// イベントを立てる。
    #[save(2)]
    Event(#[save(1)] u32),
}

/// 一つの工場の、番号ごとの届け先。
#[derive(Debug, Default, PartialEq, Eq, Save)]
pub(crate) struct Watches {
    /// 立体表示の知らせ。
    #[save(1)]
    stereo: BTreeMap<u32, Target>,
    /// 隠れの知らせ。
    #[save(2)]
    occlusion: BTreeMap<u32, Target>,
}

impl Watches {
    const fn of(&mut self, watch: Watch) -> &mut BTreeMap<u32, Target> {
        match watch {
            Watch::Stereo => &mut self.stereo,
            Watch::Occlusion => &mut self.occlusion,
        }
    }

    /// `target` を登録して番号を返す。
    ///
    /// # 契約
    /// - 拒む: 同じ届け先が登録済みなら `None`
    /// - 後: 1 からの使っていない一番小さい番号で覚えた @test(sake::guests dxginotify::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    fn add(&mut self, watch: Watch, target: Target) -> Option<u32> {
        let registered = self.of(watch);
        if registered.values().any(|held| *held == target) {
            return None;
        }
        let cookie = (1..=u32::MAX).find(|cookie| !registered.contains_key(cookie))?;
        registered.insert(cookie, target);
        Some(cookie)
    }

    /// 番号 `cookie` の登録を消す (無い番号は何もしない)。
    ///
    /// # 契約
    /// - 後: 番号の登録が無い @test(sake::guests dxginotify::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    fn remove(&mut self, watch: Watch, cookie: u32) {
        self.of(watch).remove(&cookie);
    }
}

impl Dxgi {
    fn watches(&mut self, id: Id) -> Result<&mut Watches, End> {
        let Kind::Factory { watches, .. } = &mut self.object_mut(id)?.kind else {
            return Err(state("工場でないオブジェクト"));
        };
        Ok(watches)
    }
}

/// 面 `this` の工場の番号。
fn factory(ctx: &Ctx<'_, '_, Dxgi>, api: &'static str, this: u32) -> Result<Id, End> {
    let id = ctx.dll().id(api, this)?;
    let Kind::Factory { .. } = ctx.dll().object(id)?.kind else {
        return Err(unsupported(api, DxgiCase::NotFactory));
    };
    Ok(id)
}

/// 窓への知らせの登録。
///
/// # 契約
/// - 拒む: 工場でない、書けない出力先なら `End`
/// - 後: 出力先か窓が NULL なら DXGI_ERROR_INVALID_CALL。無い窓は最後のエラーを ERROR_INVALID_WINDOW_HANDLE にして同じ答え。登録済みの窓も同じ答え。他は番号を書き、窓へ `message` を積んで S_OK @test(sake::guests dxgimore::the_default_host_matches_windows) @test(sake::guests dxginotify::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 登録した後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Watch, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn register_window(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, watch: Watch, (this, window, message, out): (u32, u32, u32, u32)) -> Result<Reply, End> {
    let id = factory(ctx, api, this)?;
    if window == 0 || out == 0 {
        return Ok(Reply::Return(INVALID_CALL));
    }
    if needs::window_face(ctx, Hwnd(window)).is_none() {
        ctx.set_last_error(WinError::INVALID_WINDOW_HANDLE)?;
        return Ok(Reply::Return(INVALID_CALL));
    }
    let Some(cookie) = ctx.dll_mut().watches(id)?.add(watch, Target::Window(window)) else {
        return Ok(Reply::Return(INVALID_CALL));
    };
    put_words(ctx, api, Va::new(out), [cookie])?;
    needs::post_to_window(ctx, Hwnd(window), message)?;
    Ok(Reply::Return(S_OK))
}

/// イベントへの知らせの登録。
///
/// # 契約
/// - 拒む: 工場でない、イベントでない物のハンドル、書けない出力先なら `End`
/// - 後: 出力先かハンドルが NULL なら DXGI_ERROR_INVALID_CALL。開いていないハンドルは最後のエラーを ERROR_INVALID_HANDLE にして同じ答え。登録済みのイベントも同じ答え。他は番号を書き、イベントを立てて S_OK @test(sake::guests dxgimore::the_default_host_matches_windows) @test(sake::guests dxginotify::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 登録した後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Watch, (u32, Handle, u32)) -> Result<Reply, End>)]
fn register_event(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, watch: Watch, (this, event, out): (u32, Handle, u32)) -> Result<Reply, End> {
    let id = factory(ctx, api, this)?;
    if event.0 == 0 || out == 0 {
        return Ok(Reply::Return(INVALID_CALL));
    }
    let object = match needs::named(ctx, event) {
        Named::Event(object) => object,
        Named::Other => return Err(unsupported(api, DxgiCase::EventHandle)),
        Named::Nothing => {
            ctx.set_last_error(WinError::INVALID_HANDLE)?;
            return Ok(Reply::Return(INVALID_CALL));
        }
    };
    let Some(cookie) = ctx.dll_mut().watches(id)?.add(watch, Target::Event(event.0)) else {
        return Ok(Reply::Return(INVALID_CALL));
    };
    put_words(ctx, api, Va::new(out), [cookie])?;
    needs::raise(ctx, object)?;
    Ok(Reply::Return(S_OK))
}

/// 登録を消す。
///
/// # 契約
/// - 拒む: 工場でなければ `End`
/// - 後: 番号の登録が無い (無い番号は何もしない) @test(sake::guests dxgimore::the_default_host_matches_windows) @test(sake::guests dxginotify::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Watch, (u32, u32)) -> Result<Reply, End>)]
fn unregister(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, watch: Watch, (this, cookie): (u32, u32)) -> Result<Reply, End> {
    let id = factory(ctx, api, this)?;
    ctx.dll_mut().watches(id)?.remove(watch, cookie);
    Ok(Reply::Return(0))
}

/// IDXGIFactory2::RegisterStereoStatusWindow。
///
/// # 契約
/// - 拒む: [`register_window`] の拒むもの
/// - 後: [`register_window`] の答え @test(sake::guests dxginotify::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`register_window`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Hwnd, Param, Va)) -> Result<Reply, End>)]
pub(super) fn register_stereo_window(ctx: &mut Ctx<'_, '_, Dxgi>, (this, window, message, out): (ComObject, Hwnd, Param, Va)) -> Result<Reply, End> {
    register_window(ctx, "IDXGIFactory2::RegisterStereoStatusWindow", Watch::Stereo, (this.0, window.0, message.0, out.get()))
}

/// IDXGIFactory2::RegisterOcclusionStatusWindow。
///
/// # 契約
/// - 拒む: [`register_window`] の拒むもの
/// - 後: [`register_window`] の答え @test(sake::guests dxginotify::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`register_window`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Hwnd, Param, Va)) -> Result<Reply, End>)]
pub(super) fn register_occlusion_window(ctx: &mut Ctx<'_, '_, Dxgi>, (this, window, message, out): (ComObject, Hwnd, Param, Va)) -> Result<Reply, End> {
    register_window(ctx, "IDXGIFactory2::RegisterOcclusionStatusWindow", Watch::Occlusion, (this.0, window.0, message.0, out.get()))
}

/// IDXGIFactory2::RegisterStereoStatusEvent。
///
/// # 契約
/// - 拒む: [`register_event`] の拒むもの
/// - 後: [`register_event`] の答え @test(sake::guests dxginotify::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`register_event`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Handle, Va)) -> Result<Reply, End>)]
pub(super) fn register_stereo_event(ctx: &mut Ctx<'_, '_, Dxgi>, (this, event, out): (ComObject, Handle, Va)) -> Result<Reply, End> {
    register_event(ctx, "IDXGIFactory2::RegisterStereoStatusEvent", Watch::Stereo, (this.0, event, out.get()))
}

/// IDXGIFactory2::RegisterOcclusionStatusEvent。
///
/// # 契約
/// - 拒む: [`register_event`] の拒むもの
/// - 後: [`register_event`] の答え @test(sake::guests dxginotify::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`register_event`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Handle, Va)) -> Result<Reply, End>)]
pub(super) fn register_occlusion_event(ctx: &mut Ctx<'_, '_, Dxgi>, (this, event, out): (ComObject, Handle, Va)) -> Result<Reply, End> {
    register_event(ctx, "IDXGIFactory2::RegisterOcclusionStatusEvent", Watch::Occlusion, (this.0, event, out.get()))
}

/// IDXGIFactory2::UnregisterStereoStatus。
///
/// # 契約
/// - 拒む: [`unregister`] の拒むもの
/// - 後: [`unregister`] の答え @test(sake::guests dxginotify::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Param)) -> Result<Reply, End>)]
pub(super) fn unregister_stereo(ctx: &mut Ctx<'_, '_, Dxgi>, (this, cookie): (ComObject, Param)) -> Result<Reply, End> {
    unregister(ctx, "IDXGIFactory2::UnregisterStereoStatus", Watch::Stereo, (this.0, cookie.0))
}

/// IDXGIFactory2::UnregisterOcclusionStatus。
///
/// # 契約
/// - 拒む: [`unregister`] の拒むもの
/// - 後: [`unregister`] の答え @test(sake::guests dxginotify::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Param)) -> Result<Reply, End>)]
pub(super) fn unregister_occlusion(ctx: &mut Ctx<'_, '_, Dxgi>, (this, cookie): (ComObject, Param)) -> Result<Reply, End> {
    unregister(ctx, "IDXGIFactory2::UnregisterOcclusionStatus", Watch::Occlusion, (this.0, cookie.0))
}

/// IDXGIFactory1::IsCurrent。
///
/// # 契約
/// - 拒む: 工場でなければ `End`
/// - 後: TRUE (sake のアダプタは増減しない) @test(sake::guests dxgimore::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn is_current(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (ComObject,)) -> Result<Reply, End> {
    factory(ctx, "IDXGIFactory1::IsCurrent", this.0)?;
    Ok(Reply::Return(1))
}

/// IDXGIFactory::CreateSoftwareAdapter。
///
/// # 契約
/// - 拒む: 工場でない、モジュールを渡した、書けない出力先なら `End`
/// - 後: モジュールが NULL なら、出力先があれば NULL を書いて DXGI_ERROR_INVALID_CALL @test(sake::guests dxgimore::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Handle, Va)) -> Result<Reply, End>)]
pub(super) fn create_software_adapter(ctx: &mut Ctx<'_, '_, Dxgi>, (this, module, out): (ComObject, Handle, Va)) -> Result<Reply, End> {
    const API: &str = "IDXGIFactory::CreateSoftwareAdapter";
    factory(ctx, API, this.0)?;
    if module.0 != 0 {
        return Err(unsupported(API, DxgiCase::SoftwareModule));
    }
    if out.get() != 0 {
        put(ctx, API, out.get(), &0u32.to_le_bytes())?;
    }
    Ok(Reply::Return(INVALID_CALL))
}

/// IDXGIFactory2::GetSharedResourceAdapterLuid。
///
/// sake は資源を共有するハンドルを作らないので、渡るハンドルは共有のハンドルでない。
///
/// # 契約
/// - 拒む: 工場でなければ `End`
/// - 後: 出力先かハンドルが NULL なら DXGI_ERROR_INVALID_CALL。他は出力先に触らず、共有のハンドルでない時の答え @test(sake::guests dxgimore::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Handle, Va)) -> Result<Reply, End>)]
pub(super) fn shared_resource_adapter_luid(ctx: &mut Ctx<'_, '_, Dxgi>, (this, resource, out): (ComObject, Handle, Va)) -> Result<Reply, End> {
    factory(ctx, "IDXGIFactory2::GetSharedResourceAdapterLuid", this.0)?;
    Ok(Reply::Return(if resource.0 == 0 || out.get() == 0 { INVALID_CALL } else { NOT_SHARED }))
}

#[cfg(test)]
mod tests {
    use super::{Target, Watch, Watches};
    use proptest::prelude::*;
    use std::collections::BTreeSet;

    proptest! {
        /// 登録の番号は使っていない一番小さい数で、同じ届け先は二度登録できない。
        #[test]
        fn cookies_are_the_smallest_free(steps in proptest::collection::vec((any::<bool>(), 1u32..6), 0..64)) {
            let mut watches = Watches::default();
            let mut used = BTreeSet::new();
            for (add, value) in steps {
                if add {
                    let free = (1..=u32::MAX).find(|cookie| !used.contains(cookie));
                    let held = watches.stereo.values().any(|target| *target == Target::Event(value));
                    let made = watches.add(Watch::Stereo, Target::Event(value));
                    prop_assert_eq!(made, if held { None } else { free });
                    used.extend(made);
                } else {
                    watches.remove(Watch::Stereo, value);
                    used.remove(&value);
                }
                prop_assert!(watches.occlusion.is_empty());
            }
        }
    }
}
