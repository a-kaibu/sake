//! システムの書体の集まり (IDWriteFontCollection から IDWriteFontCollection3) と、それを返す工場の方法。

use sake::win::portable::WordOut;
use super::api::{answered, created, made, works};
use super::cases::DwriteCase;
use super::factory::begun;
use super::first::Work;
use super::fonts::{Collections, FamilyRow, JAPANESE, Look, WESTERN};
use super::held::{factory_mut, kind_at, referenced};
use super::object::{Asked, Face, Home, Kind, Model};
use super::Dwrite;
use sake::end::End;
use sake::run::CodePage;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{Bool32, ComObject, EnumNumber};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::step::Guest;
use sake_dwrite_core::collections::{Fonts, Subject, Table, model_of, rows};

/// 集まり `this` の家族の並び。
///
/// # 契約
/// - 拒む: 集まりでないポインタなら `End`
/// - 後: 機械の ANSI コードページと、分け方と、更新を確かめた後かで決まる並び @test(sake::guests dwfonts::the_default_host_matches_windows) @test(sake::guests dwfresh::the_default_host_matches_windows) @test(sake::guests dwtypo::the_default_host_matches_windows) @test(sake::guests dwtypofresh::the_default_host_matches_windows)
pub(super) fn families(ctx: &Ctx<'_, '_, Dwrite>, api: &'static str, this: u32) -> Result<&'static [FamilyRow], End> {
    let Kind::Collection { model, renewed, .. } = kind_at(ctx, api, this)? else { return Err(unsupported(api, DwriteCase::NotObject)) };
    Ok(rows(machine(ctx.core().code_page), *model, *renewed))
}

/// 工場 `factory` のいつもの集まり ([`Asked::USUAL`]) の家族の並び。
///
/// # 契約
/// - 拒む: 工場でないポインタなら `End`
/// - 後: 更新を確かめた工場なら、確かめた後の並び @test(sake::guests dwfall::the_default_host_matches_windows)
pub(super) fn usual_families(ctx: &Ctx<'_, '_, Dwrite>, api: &'static str, factory: u32) -> Result<&'static [FamilyRow], End> {
    let Kind::Factory(body) = kind_at(ctx, api, factory)? else { return Err(unsupported(api, DwriteCase::NotObject)) };
    Ok(rows(machine(ctx.core().code_page), Asked::USUAL.model, body.checked))
}

/// ANSI コードページ `page` の機械の書体の集まり。
pub(super) const fn machine(page: CodePage) -> &'static Collections {
    match page {
        CodePage::Western => &WESTERN,
        CodePage::Japanese => &JAPANESE,
    }
}

impl Table for Dwrite {
    fn collection(&self, this: ComObject) -> Option<(Model, bool)> {
        match self.objects.kind_ref(this.0)? {
            Kind::Collection { model, renewed, .. } => Some((*model, *renewed)),
            Kind::Factory(_) | Kind::Format(_) | Kind::Layout(_) | Kind::Params(_) | Kind::Substitution | Kind::Fallback { .. } | Kind::Family { .. } | Kind::List { .. } | Kind::Font { .. } | Kind::FontFace { .. } | Kind::File { .. } | Kind::Loader | Kind::Strings(_) => None,
        }
    }

    fn font(&self, this: ComObject) -> Option<Look> {
        match self.objects.kind_ref(this.0)? {
            Kind::Font { look, .. } => Some(*look),
            Kind::Factory(_) | Kind::Format(_) | Kind::Layout(_) | Kind::Params(_) | Kind::Substitution | Kind::Fallback { .. } | Kind::Collection { .. } | Kind::Family { .. } | Kind::List { .. } | Kind::FontFace { .. } | Kind::File { .. } | Kind::Loader | Kind::Strings(_) => None,
        }
    }

    fn face(&self, this: ComObject) -> Option<Look> {
        match self.objects.kind_ref(this.0)? {
            Kind::FontFace { face, .. } => Some(face.look),
            Kind::Factory(_) | Kind::Format(_) | Kind::Layout(_) | Kind::Params(_) | Kind::Substitution | Kind::Fallback { .. } | Kind::Collection { .. } | Kind::Family { .. } | Kind::List { .. } | Kind::Font { .. } | Kind::File { .. } | Kind::Loader | Kind::Strings(_) => None,
        }
    }
}

/// 方法に貸すオブジェクトの表と呼び出し元のメモリと機械の書体。
pub(super) fn collections<'a>(ctx: &'a mut Ctx<'_, '_, Dwrite>) -> Fonts<'a> {
    let (process, machine) = (ctx.process(), machine(ctx.core().code_page));
    let (dwrite, _, _, env) = ctx.layers();
    Fonts { subject: Subject::Font, table: dwrite, guest: Guest::new(env, process), machine }
}

/// [`collections`] の、ポインタを書体の実体として引くもの。
pub(super) fn faces<'a>(ctx: &'a mut Ctx<'_, '_, Dwrite>) -> Fonts<'a> {
    Fonts { subject: Subject::Face, ..collections(ctx) }
}

/// 工場 `factory` の、求め方 `asked` のシステムの書体の集まりに、参照を一つ足す。
///
/// # 契約
/// - 拒む: 工場でないポインタか、COM の区画を作れなければ `End`
/// - 後: 同じ求め方の集まりが生きていれば同じポインタ、無ければ工場の参照を一つ持つ、参照 1 の新しい集まり @test(sake::guests dwcollect::the_default_host_matches_windows) @test(sake::guests dwhold::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, u32, Asked) -> Result<u32, End>)]
pub(super) fn system_collection(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, factory: u32, asked: Asked) -> Result<u32, End> {
    let body = factory_mut(ctx, api, factory)?;
    let renewed = body.checked;
    if let Some((_, known)) = body.collections.iter().find(|(known, _)| *known == asked).copied() {
        referenced(ctx, api, known)?;
        return Ok(known);
    }
    referenced(ctx, api, factory)?;
    let collection = created(ctx, Face::Main, Kind::Collection { factory, model: asked.model, renewed })?;
    factory_mut(ctx, api, factory)?.collections.push((asked, collection));
    Ok(collection)
}

/// 更新を確かめた呼び出しが残す最後のエラー。変えなければ `None`。
///
/// # 契約
/// - 拒む: 最後のエラーを変えない場合 (CI の Windows Server の二度目から) は `None`
/// - 後: 工場で初めてなら 0。二度目からは、CI の Windows Server は変えず、808 の Windows 11 は 3 (登録された置き場所の一つが無い) @test(sake::guests dwfirstchecked::the_default_host_matches_windows) @test(sake::guests japan::dwcollect::the_japanese_host_matches_windows)
const fn left_by_check(first: bool, machine: CodePage) -> Option<WinError> {
    match (first, machine) {
        (true, CodePage::Western | CodePage::Japanese) => Some(WinError::SUCCESS),
        (false, CodePage::Western) => None,
        (false, CodePage::Japanese) => Some(WinError::PATH_NOT_FOUND),
    }
}

/// システムの書体の集まりを `out` へ書く。
///
/// # 契約
/// - 拒む: 工場でないポインタなら `End`。書けない出力先なら access violation
/// - 後: [`system_collection`] の集まり。プロセスで初めての形式か集まりなら最後のエラーが 0、更新を確かめる呼び出し (`check` が 0 でない) なら最後のエラーは [`left_by_check`]。初めて更新を確かめた工場は、それまでの集まりを分け合うのをやめる @test(sake::guests dwfirstchecked::the_default_host_matches_windows) @test(sake::guests dwfirstlist::the_default_host_matches_windows) @test(sake::guests dwcollect::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, (u32, WordOut, u32), Asked) -> Result<Reply, End>)]
fn gathered(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, (this, out, check): (u32, WordOut, u32), asked: Asked) -> Result<Reply, End> {
    if let Err(reply) = begun(ctx, api, this, out)? {
        return Ok(reply);
    }
    works(ctx, Work::Format)?;
    if check != 0 {
        let body = factory_mut(ctx, api, this)?;
        let first = !core::mem::replace(&mut body.checked, true);
        if first {
            body.collections.clear();
        }
        if let Some(error) = left_by_check(first, ctx.core().code_page) {
            ctx.set_last_error(error)?;
        }
    }
    let collection = system_collection(ctx, api, this, asked)?;
    families(ctx, api, collection)?;
    answered(ctx, out, collection)
}

/// IDWriteFactory::GetSystemFontCollection。
///
/// # 契約
/// - 拒む: 工場でないポインタなら `End`。書けない出力先なら access violation
/// - 後: 太さ・幅・傾きの分け方の集まりを書いて S_OK @test(sake::guests dwobj::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, WordOut, Bool32)) -> Result<Reply, End>)]
pub(super) fn get_system_font_collection(ctx: &mut Ctx<'_, '_, Dwrite>, (this, out, check): (ComObject, WordOut, Bool32)) -> Result<Reply, End> {
    gathered(ctx, "IDWriteFactory::GetSystemFontCollection", (this.0, out, check.0), Asked::USUAL)
}

/// IDWriteFactory3::GetSystemFontCollection。
///
/// # 契約
/// - 拒む: 工場でないポインタなら `End`。書けない出力先なら access violation
/// - 後: 太さ・幅・傾きの分け方の集まりを書いて S_OK @test(sake::guests dwcollect::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Bool32, WordOut, Bool32)) -> Result<Reply, End>)]
pub(super) fn get_system_font_collection_3(ctx: &mut Ctx<'_, '_, Dwrite>, (this, remote, out, check): (ComObject, Bool32, WordOut, Bool32)) -> Result<Reply, End> {
    gathered(ctx, "IDWriteFactory3::GetSystemFontCollection", (this.0, out, check.0), Asked { remote: remote.0 != 0, model: Model::Shapes })
}

/// IDWriteFactory6::GetSystemFontCollection。
///
/// # 契約
/// - 拒む: 工場でないポインタなら `End`。書けない出力先なら access violation
/// - 後: 頼まれた分け方 ([`model_of`]) の集まりを書いて S_OK @test(sake::guests dwcollect::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Bool32, EnumNumber, WordOut)) -> Result<Reply, End>)]
pub(super) fn get_system_font_collection_6(ctx: &mut Ctx<'_, '_, Dwrite>, (this, remote, model, out): (ComObject, Bool32, EnumNumber, WordOut)) -> Result<Reply, End> {
    gathered(ctx, "IDWriteFactory6::GetSystemFontCollection", (this.0, out, 0), Asked { remote: remote.0 != 0, model: model_of(model.0) })
}

/// IDWriteFactory7::GetSystemFontCollection。
///
/// # 契約
/// - 拒む: 工場でないポインタなら `End`。書けない出力先なら access violation
/// - 後: 頼まれた分け方 ([`model_of`]) の集まりを書いて S_OK @test(sake::guests dwcollect::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Bool32, EnumNumber, WordOut)) -> Result<Reply, End>)]
pub(super) fn get_system_font_collection_7(ctx: &mut Ctx<'_, '_, Dwrite>, (this, remote, model, out): (ComObject, Bool32, EnumNumber, WordOut)) -> Result<Reply, End> {
    gathered(ctx, "IDWriteFactory7::GetSystemFontCollection", (this.0, out, 0), Asked { remote: remote.0 != 0, model: model_of(model.0) })
}

/// 集まり `this` の家族 `row` を新しく作る。
///
/// # 契約
/// - 拒む: 集まりでないポインタか、COM の区画を作れなければ `End`
/// - 後: 集まりの参照を一つ持つ、参照 1 の家族のポインタ @test(sake::guests dwobj::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, u32, &FamilyRow) -> Result<u32, End>)]
pub(super) fn family_made(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, this: u32, row: &'static FamilyRow) -> Result<u32, End> {
    referenced(ctx, api, this)?;
    created(ctx, Face::Main, Kind::Family { collection: this, row })
}

/// 家族 `home` の書体 `look` を新しく作り、`out` へ書いて S_OK を返す。
///
/// # 契約
/// - 拒む: 家族か集まりをゲストが多く放して忘れていれば `End`。書けない出力先なら access violation
/// - 後: 集まりと家族の参照を一つずつ持つ、参照 1 の書体のポインタ @test(sake::guests dwobj::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, WordOut, (Home, Look)) -> Result<Reply, End>)]
pub(super) fn font_made(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, out: WordOut, (home, look): (Home, Look)) -> Result<Reply, End> {
    referenced(ctx, api, home.collection)?;
    referenced(ctx, api, home.family)?;
    made(ctx, out, Kind::Font { home, look })
}
