//! 書体の実体を、工場で分け合って作る所。書体の方法は [`sake_dwrite_core::fonts::calls`] と [`sake_dwrite_core::giving`]。

use super::Dwrite;
use super::api::created;
use super::file::file_made;
use super::fonts::Look;
use super::held::{factory_mut, referenced};
use super::object::{Face, FontFace, Kind};
use sake::end::End;
use sake::win::ctx::Ctx;

/// ファイルから実体を作る呼び出しの名前。
const MADE_API: &str = "IDWriteFactory";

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
    let face = created(ctx, Face::Main, Kind::FontFace { face: FontFace { factory, look, file, declared: look.row.kind }, tables: Vec::new() })?;
    factory_mut(ctx, api, factory)?.faces.push((look.key(), face));
    Ok(face)
}

/// 工場が書体のファイルから作る実体。
pub(super) struct Built {
    /// 呼び出し元のファイルのオブジェクト。
    pub(super) file: u32,
    /// 書体。
    pub(super) look: Look,
    /// 実体の種類。
    pub(super) kind: u32,
}

/// 工場 `factory` の `built` の実体。書体から引いた実体とは別に、鍵と種類の同じ実体が生きていればそれ (guest/dwfiles.golden)。実体はファイルと
/// 工場の参照を一つずつ持つ。
///
/// # 契約
/// - 拒む: 工場でないポインタなら `End`
/// - 後: 実体の参照を一つ持つポインタ @test(sake::guests dwfiles::the_default_host_matches_windows)
pub(super) fn built(ctx: &mut Ctx<'_, '_, Dwrite>, factory: u32, Built { file, look, kind }: Built) -> Result<u32, End> {
    let key = (look.key(), kind);
    let known = factory_mut(ctx, MADE_API, factory)?.made.iter().find(|(known, _)| *known == key).map(|(_, face)| *face);
    if let Some(face) = known {
        referenced(ctx, MADE_API, face)?;
        return Ok(face);
    }
    referenced(ctx, MADE_API, file)?;
    referenced(ctx, MADE_API, factory)?;
    let face = created(ctx, Face::Main, Kind::FontFace { face: FontFace { factory, look, file, declared: kind }, tables: Vec::new() })?;
    factory_mut(ctx, MADE_API, factory)?.made.push((key, face));
    Ok(face)
}
