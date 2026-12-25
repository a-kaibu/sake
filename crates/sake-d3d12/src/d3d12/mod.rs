//! Direct3D 12 (d3d12.dll): 装置の作成、根の署名 (root signature) の直列化と読み戻し、入口が返すオブジェクト。
//!
//! 答えは GPU の無い Windows の WARP のもの (guest/d3d12dev.golden)。根の署名の規則 ([`root`]) はゲストのメモリに触れない
//! 純な関数で、ここはオブジェクトの表と最後のエラーを持つ。

mod api;
pub mod cases;
mod device;
mod needs;
mod object;
mod opening;
#[cfg(kani)]
mod proofs;
mod root;
pub mod vtables;

use sake_save::Save;
use std::collections::BTreeMap;

use crate::d3dcompiler::D3dcompiler;
use sake::end::End;
use sake::win::adapters::DisplayAdapter;
use sake::win::ctx::Ctx;
use sake::win::leaf::Continues;
use sake::win::ole32::com::Counted;
use sake::win::{Reply, state};

use self::object::Object;

/// d3d12.dll の状態。
#[derive(Debug, Default, Save)]
pub struct D3d12 {
    /// 作ったオブジェクト (始めのポインタの番地から)。
    #[save(1)]
    objects: Counted<Object>,
    /// ポインタの番地から、そのオブジェクトの始めのポインタの番地。
    #[save(2)]
    faces: BTreeMap<u32, u32>,
    /// [`DisplayAdapter::Screen`] の生きている装置の始めのポインタ (装置はアダプターごとに一つ)。
    #[save(3)]
    screen: Option<u32>,
    /// D3D12CreateDevice を呼んだことがあるか (アダプターに届く前に断るときの最後のエラーを決める)。
    #[save(4)]
    visited: bool,
    /// [`DisplayAdapter::Software`] の生きている装置の始めのポインタ。
    #[save(5, absent = None)]
    software: Option<u32>,
    /// 実験の機能 D3D12TiledResourceTier4 を入れてあるか。
    #[save(6, absent = false)]
    tiled: bool,
}

impl D3d12 {
    /// アダプター `adapter` の生きている装置の始めのポインタ。
    const fn device(&self, adapter: DisplayAdapter) -> Option<u32> {
        match adapter {
            DisplayAdapter::Screen => self.screen,
            DisplayAdapter::Software => self.software,
        }
    }

    /// アダプター `adapter` の生きている装置の始めのポインタの置き場所。
    const fn device_mut(&mut self, adapter: DisplayAdapter) -> &mut Option<u32> {
        match adapter {
            DisplayAdapter::Screen => &mut self.screen,
            DisplayAdapter::Software => &mut self.software,
        }
    }

    /// 生きている装置 `first` のアダプター。
    fn adapter_of(&self, first: u32) -> Option<DisplayAdapter> {
        DisplayAdapter::ALL.into_iter().find(|adapter| self.device(*adapter) == Some(first))
    }

    /// 生きている装置の始めのポインタの全て。
    fn devices(&self) -> impl Iterator<Item = u32> + use<> {
        DisplayAdapter::ALL.map(|adapter| self.device(adapter)).into_iter().flatten()
    }

    /// 実験の機能を入れてあるかを `tiled` にする。
    ///
    /// # 契約
    /// - 拒む: 装置がオブジェクトの表に無ければ内部の不変条件の違反
    /// - 後: 変わったなら生きている装置は全て外れる。同じなら何も変えない @test(sake::guests d3d12rest::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 装置を外す途中で止まる
    fn switch(&mut self, tiled: bool) -> Result<(), End> {
        if core::mem::replace(&mut self.tiled, tiled) == tiled {
            return Ok(());
        }
        for first in self.devices() {
            let device = self.objects.counted_value(first).ok_or(state("生きている装置が表に無い"))?;
            self.objects.counted_put(first, device.reset())?;
        }
        Ok(())
    }
}

sake::win::leaf::leaf!(D3d12, D3d12, continues opening::Opening, beside D3dcompiler, interfaces &vtables::INTERFACES);

impl Continues for D3d12 {
    fn returned(ctx: &mut Ctx<'_, '_, D3d12>, next: opening::Opening, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
        opening::returned(ctx, next, result, contents)
    }
}

/// この DLL の関数の表。win/d3d12/ の下の `static APIS` を全て並べる。
static TABLES: [&[sake::win::api::Api]; 1] = [
    &api::APIS,
];

impl sake::win::ctx::SetsLastError for D3d12 {}
