//! Direct3D 9 のオブジェクトの種類と、番地から引くこと。参照の数は [`counts`]。

use sake_d3d9_core::d3d9::sizes::total;
use sake_save::Save;
use sake_ordered::BTreeMap;

use super::D3d9;
use super::block::Block;
use super::chain::Chain;
use super::code::Stage;
use super::declaration::Declaration;
use super::device::{Device, USAGE_RENDERTARGET};
use super::image::{Extent, Image, POOL_DEFAULT, Pixels};
use super::query::Query;
use super::shader::Shader;
use super::texture::{Form, Place, Texture};
use super::validator::Validator;
use super::vtables;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::ComObject;
use crate::d3d9::cases::D3d9Case;
use sake::win::ctx::Ctx;
use sake_d3d9_core::common::Guid;
use sake_d3d9_core::common::lives::{self, Link};
use sake_d3d9_core::d3d9::reset::Held;
use sake::win::ole32::com::Interface;
use sake::win::state;
use self::counts::retain;

pub(super) mod counts;
mod lookup;
#[cfg(kani)]
mod proofs;

mod types;
mod kinds;

pub(in crate::d3d9) use types::*;
pub(in crate::d3d9) use kinds::*;

impl D3d9 {
    /// 装置 `device` の DEFAULT の資源のバイト数の和。
    ///
    /// # 契約
    /// - 拒む: 面のバイト数が 32 ビットに収まらなければ `End`
    /// - 後: 装置の面・テクスチャの段・頂点とインデックスのバッファのうち、置き場所が DEFAULT のもののバイト数の和 @test(sake::guests d3d9view::the_default_host_matches_windows)
    pub(super) fn video_bytes(&self, device: u32) -> Result<u64, End> {
        let mut lengths = Vec::new();
        for object in self.objects.values() {
            if object.kind.owner() != Some(device) {
                continue;
            }
            let images = match &object.kind {
                Kind::Surface(Surface::Back { image, .. } | Surface::Own { image, .. }) => std::slice::from_ref(image).iter().collect(),
                Kind::Texture(texture) => texture.images(),
                Kind::VertexBuffer(buffer) | Kind::IndexBuffer(buffer) => {
                    if buffer.pool == POOL_DEFAULT {
                        lengths.push(buffer.length);
                    }
                    Vec::new()
                }
                Kind::Factory | Kind::Device(_) | Kind::Surface(Surface::Level { .. }) | Kind::Declaration(_) | Kind::Shader(_) | Kind::Validator(_) | Kind::StateBlock(_) | Kind::SwapChain(_) | Kind::Query(_) | Kind::Volume(_) => Vec::new(),
            };
            for image in images {
                if image.shape.pool == POOL_DEFAULT {
                    lengths.push(image.shape.bytes()?);
                }
            }
        }
        Ok(total(lengths))
    }

    /// オブジェクト `this` の装置が失われているか。装置を持たないオブジェクトは偽。
    ///
    /// # 契約
    /// - 後: `this` が装置ならその装置の、他は作った装置の状態 @test(sake::guests d3d9reset::the_default_host_matches_windows)
    pub(super) fn lost(&self, this: u32) -> bool {
        let kind = |at: u32| self.objects.get(&at).map(|object| &object.kind);
        let device = match kind(self.keeper(this)) {
            Some(Kind::Device(device)) => Some(&**device),
            Some(other) => match other.owner().and_then(kind) {
                Some(Kind::Device(device)) => Some(&**device),
                _ => None,
            },
            None => None,
        };
        device.is_some_and(|device| device.lost)
    }

    /// 装置 `device` の作った物のうち、アプリが参照を持ったままだと Reset を失敗させるものがあるか。`implicit` は 0 番のスワップチェーン。
    ///
    /// # 契約
    /// - 後: 参照のある物のうち [`Held::blocks_reset`] が真のものがあれば真 @test(sake::guests d3d9reset::the_default_host_matches_windows)
    pub(super) fn blocks_reset(&self, device: u32, implicit: u32) -> bool {
        for (at, object) in &self.objects {
            if object.refs != 0 && object.kind.owner() == Some(device) && object.kind.held(*at == implicit).is_some_and(Held::blocks_reset) {
                return true;
            }
        }
        false
    }

    /// 面 `surface` の中身を持つオブジェクト。
    ///
    /// # 契約
    /// - 後: テクスチャの段の面ならテクスチャ、他は `surface` 自身 @test(sake::guests d3d9view::the_default_host_matches_windows)
    pub(super) fn keeper(&self, surface: u32) -> u32 {
        lives::keeper(self, surface)
    }

    /// 作った区画 `addr` を、見せる参照 `refs` のオブジェクトとして覚える。
    #[flux_rs::spec(fn(&mut Self, u32, u32, Kind))]
    pub(super) fn adopt(&mut self, addr: u32, refs: u32, kind: Kind) {
        self.objects.insert(addr, Object { refs, pins: 0, private: BTreeMap::new(), priority: 0, kind });
    }
}

/// `kind` の新しいオブジェクトを、見せる参照 `refs` で作る。
#[flux_rs::spec(fn(&mut Ctx<D3d9>, u32, Kind) -> Result<u32, End>)]
pub(super) fn new_object(ctx: &mut Ctx<'_, '_, D3d9>, refs: u32, kind: Kind) -> Result<u32, End> {
    let addr = ctx.com_object(kind.com_kind().interface())?;
    ctx.dll_mut().adopt(addr, refs, kind);
    Ok(addr)
}

/// 装置 `device` のものとして参照 1 のオブジェクトを作り、装置の参照を一つ取る。
///
/// # 契約
/// - 拒む: COM の区画を作れないか、装置の参照があふれれば `End`
/// - 後: 新しいオブジェクトの番地。装置の参照は一つ増える @test(sake::guests d3d9init::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, Kind) -> Result<u32, End>)]
pub(super) fn new_child(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, device: u32, kind: Kind) -> Result<u32, End> {
    retain(ctx.dll_mut(), api, device)?;
    new_object(ctx, 1, kind)
}

/// 装置 `device` のものとして参照 1 のオブジェクトを作り、番地を `out` に書いて D3D_OK を返す。
///
/// # 契約
/// - 拒む: [`new_child`] の拒むものか、書けない出力先なら `End`
/// - 後: `out` に新しいオブジェクトの番地。装置の参照は一つ増える @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — オブジェクトを作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, Kind, u32) -> Result<Reply, End>)]
pub(super) fn give_child(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, device: u32, kind: Kind, out: u32) -> Result<Reply, End> {
    let made = new_child(ctx, api, device, kind)?;
    super::image::put_words(ctx, api, out, &[made])?;
    Ok(Reply::Return(super::D3D_OK))
}
