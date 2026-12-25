//! Direct3D 8 のオブジェクトの表の、参照と留めの数え方への渡し方。数え方は [`sake_d3d9_core::common::lives`]。

use kome::Resource;

use super::super::D3d8;
use super::super::image::Place;
use super::{Kind, Object};
use crate::counts::Counted;
pub(in crate::d3d8) use crate::counts::{pin, retain, unpin};
use crate::d3d8::cases::D3d8Case;
use sake::end::End;
use sake::guest::Va;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake_d3d9_core::common::lives::{Counts, Link, Objects, Refused, Remains, keeper};

impl Object {
    /// 参照を数えるときの、他のオブジェクトとのつながり。
    const fn link(&self) -> Link {
        match (&self.kind, self.owner) {
            (Kind::Level(level) | Kind::Volume(level), _) => Link::Part(level.texture),
            (_, Some(owner)) => Link::Owned(owner),
            (_, None) => Link::Alone,
        }
    }
}

impl Objects for D3d8 {
    type Memory = Va;

    fn life(&self, this: u32) -> Option<(Counts, Link)> {
        let object = self.objects.get(&this)?;
        Some((Counts { refs: object.refs, pins: object.pins }, object.link()))
    }

    fn count(&mut self, this: u32, counts: Counts) {
        if let Some(object) = self.objects.get_mut(&this) {
            Counts { refs: object.refs, pins: object.pins } = counts;
        }
    }

    fn take(&mut self, this: u32) -> Result<Remains<Va>, Refused> {
        let object = self.objects.remove(&this).ok_or(Refused::Broken("消す Direct3D 8 のオブジェクトが無い"))?;
        let mut remains = Remains { pinned: Vec::new(), parts: Vec::new(), memory: None, referenced: Vec::new() };
        match object.kind {
            Kind::Factory | Kind::Level(_) | Kind::Volume(_) => {}
            // 装置が消えると、装置を持ち主とする物が全て消える。
            Kind::Device(_) => remains.parts = self.objects.iter().filter_map(|(addr, child)| (child.owner == Some(this)).then_some(*addr)).collect(),
            Kind::Chain(chain) => remains.pinned = chain.surfaces().collect(),
            Kind::Surface(image) => {
                if let Place::Guest(base) = image.place {
                    remains.memory = Some(base);
                }
            }
            Kind::Texture(texture) => {
                remains.parts = texture.handed.into_values().collect();
                remains.memory = texture.memory;
            }
            Kind::Vertices(buffer) | Kind::Indices(buffer) => remains.memory = Some(buffer.base),
        }
        Ok(remains)
    }
}

impl Counted for D3d8 {
    fn stopped(api: &'static str, refused: Refused) -> End {
        match refused {
            Refused::Missing => unsupported(api, D3d8Case::NotDirect3dObject),
            Refused::Full => End::Limit(Resource::Objects),
            Refused::NotPinned => state("留めていない Direct3D 8 のオブジェクト"),
            Refused::Lent => state("Direct3D 8 の面は DC を貸さない"),
            Refused::Broken(why) => state(why),
        }
    }
}

/// `this` の参照を一つ手放し、手放した後の数を返す。
///
/// # 契約
/// - 拒む: Direct3D 8 のオブジェクトでないか、アプリの持つ参照が無いか、メモリを返せなければ `End`
/// - 後: 減らした後の数。0 になれば持ち主の参照も一つ減り、留めも無ければ消えた @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 消す途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32) -> Result<u32, End>)]
pub(in crate::d3d8) fn drop_reference(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, this: u32) -> Result<u32, End> {
    let d3d = ctx.dll();
    if d3d.object(api, keeper(d3d, this))?.is_held() { crate::counts::drop_reference(ctx, api, this) } else { Err(unsupported(api, D3d8Case::NotDirect3dObject)) }
}

#[cfg(test)]
mod tests;
