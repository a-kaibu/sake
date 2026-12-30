//! Direct3D 9 のオブジェクトの参照の数と、要らなくなったオブジェクトを消すこと。
//!
//! 実機 (guest/d3d9init.golden) の参照の数え方:
//! - 装置は作った IDirect3D9 の参照を一つ、資源・頂点の宣言・状態のブロックは装置の参照を一つずつ持つ。
//! - 裏の面と自動の深度の面は装置が持ち、見せる参照は 0 から始まる。0 から 1 になると装置の参照を一つ取り、0 に戻ると返す。
//! - テクスチャの段の面の参照は、テクスチャの参照そのもの。
//! - 装置に据えたテクスチャと頂点バッファと描く先は、参照が 0 になると装置の参照を返すが、外すまで残る (guest/d3d9state.golden・
//!   guest/d3d9view.golden)。状態のブロックの覚える資源も同じ (guest/d3d9block.golden)。
//!
//! どのオブジェクトも、見せる参照が 0 でない間だけ持ち主の参照を一つ持つ ([`retain`] と Release)。装置の持つ面・据えた資源・
//! ブロックの覚える資源は、参照の数に現れない留め ([`pin`]) で残る。参照も留めも無くなると消える。数え方と消す順は
//! [`sake_d3d9_core::common::lives`] が決め、ここは表を渡して、消えたものをゲストに返す。

use kome::Resource;

use super::super::D3d9;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3d9::cases::D3d9Case;
use sake::win::ctx::Ctx;
use sake::win::state;
use crate::counts::Counted;
pub(in crate::d3d9) use crate::counts::{pin, retain, unpin};
use sake_d3d9_core::common::lives::{Counts, Link, Objects, Refused, Remains};

impl Objects for D3d9 {
    type Memory = Va;

    fn life(&self, this: u32) -> Option<(Counts, Link)> {
        self.objects.life(this)
    }

    fn count(&mut self, this: u32, counts: Counts) {
        self.objects.count(this, counts);
    }

    fn take(&mut self, this: u32) -> Result<Remains<Va>, Refused> {
        self.objects.take(this)
    }
}

impl Counted for D3d9 {
    fn stopped(api: &'static str, refused: Refused) -> End {
        match refused {
            Refused::Missing => unsupported(api, D3d9Case::NotDirect3dObject),
            Refused::Full => End::Limit(Resource::Objects),
            Refused::NotPinned => state("留めていない Direct3D 9 のオブジェクト"),
            Refused::Lent => unsupported(api, D3d9Case::DcOutlivesSurface),
            Refused::Broken(why) => state(why),
        }
    }
}

/// 在るオブジェクト `object` の参照を増やして `out` に書く。
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, u32) -> Result<Reply, End>)]
pub(in crate::d3d9) fn give(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, object: u32, out: u32) -> Result<Reply, End> {
    retain(ctx.dll_mut(), api, object)?;
    crate::d3d9::image::put_words(ctx, api, out, &[object])?;
    Ok(Reply::Return(crate::d3d9::D3D_OK))
}
