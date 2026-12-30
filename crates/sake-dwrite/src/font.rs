//! 書体の実体を、工場で分け合って作る所。書体の方法は [`sake_dwrite_core::fonts::calls`] と [`sake_dwrite_core::giving`]。

use super::Dwrite;
use super::api::created;
use super::file::file_made;
use super::fonts::Look;
use super::held::{factory_mut, referenced};
use super::object::{Face, FontFace, Kind};
use sake::end::End;
use sake::win::ctx::Ctx;

/// 工場 `factory` の、書体 `look` の実体の新しい参照。鍵の同じ実体が生きていればそれ、無ければ工場の参照を一つと自分のファイルを持つ新しい実体。
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, u32, Look) -> Result<u32, End>)]
pub(super) fn faced(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, factory: u32, look: Look) -> Result<u32, End> {
    let known = factory_mut(ctx, api, factory)?.faces.iter().find(|(key, _)| *key == look.key()).map(|(_, face)| *face);
    if let Some(face) = known {
        referenced(ctx, api, face)?;
        return Ok(face);
    }
    let file = file_made(ctx, look.row)?;
    referenced(ctx, api, factory)?;
    let face = created(ctx, Face::Main, Kind::FontFace { face: FontFace { factory, look, file }, tables: Vec::new() })?;
    factory_mut(ctx, api, factory)?.faces.push((look.key(), face));
    Ok(face)
}
