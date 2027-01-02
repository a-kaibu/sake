//! システムの書体の集まり (IDWriteFontCollection から IDWriteFontCollection3) と、それを返す工場の方法。

use super::api::{created, works};
use super::first::Work;
use super::fonts::{Collections, FamilyRow, JAPANESE, Look, WESTERN};
use super::format::Format;
use super::held::{dropped, factory_mut, referenced};
use super::object::{Face, Home, Kind, Model};
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_dwrite_core::factory::system::{Asked, Gather, Gathered, Recheck, System, Table as SystemTable};
use sake_save::Save;
use core::fmt::Debug;
use super::Dwrite;
use sake::end::End;
use sake::run::CodePage;
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake_dwrite_core::collections::{Fonts, Subject, Table};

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
            Kind::Factory(_) | Kind::Format(_) | Kind::Layout(_) | Kind::Sign(_) | Kind::Params(_) | Kind::Substitution(_) | Kind::Interop { .. } | Kind::Fallback { .. } | Kind::Family { .. } | Kind::List { .. } | Kind::Font { .. } | Kind::FontFace { .. } | Kind::File { .. } | Kind::Loader | Kind::Analyzer | Kind::Strings(_) => None,
        }
    }

    fn font(&self, this: ComObject) -> Option<Look> {
        match self.objects.kind_ref(this.0)? {
            Kind::Font { look, .. } => Some(*look),
            Kind::Factory(_) | Kind::Format(_) | Kind::Layout(_) | Kind::Sign(_) | Kind::Params(_) | Kind::Substitution(_) | Kind::Interop { .. } | Kind::Fallback { .. } | Kind::Collection { .. } | Kind::Family { .. } | Kind::List { .. } | Kind::FontFace { .. } | Kind::File { .. } | Kind::Loader | Kind::Analyzer | Kind::Strings(_) => None,
        }
    }

    fn face_type(&self, this: ComObject) -> Option<u32> {
        match self.objects.kind_ref(this.0)? {
            Kind::FontFace { face, .. } => Some(face.declared),
            Kind::Factory(_) | Kind::Format(_) | Kind::Layout(_) | Kind::Sign(_) | Kind::Params(_) | Kind::Substitution(_) | Kind::Interop { .. } | Kind::Fallback { .. } | Kind::Collection { .. } | Kind::Family { .. } | Kind::List { .. } | Kind::Font { .. } | Kind::File { .. } | Kind::Loader | Kind::Analyzer | Kind::Strings(_) => None,
        }
    }

    fn face(&self, this: ComObject) -> Option<Look> {
        match self.objects.kind_ref(this.0)? {
            Kind::FontFace { face, .. } => Some(face.look),
            Kind::Factory(_) | Kind::Format(_) | Kind::Layout(_) | Kind::Sign(_) | Kind::Params(_) | Kind::Substitution(_) | Kind::Interop { .. } | Kind::Fallback { .. } | Kind::Collection { .. } | Kind::Family { .. } | Kind::List { .. } | Kind::Font { .. } | Kind::File { .. } | Kind::Loader | Kind::Analyzer | Kind::Strings(_) => None,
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
    let system = &factory_mut(ctx, api, factory)?.system;
    let renewed = system.renewed();
    if let Some(known) = system.known(asked) {
        referenced(ctx, api, known)?;
        return Ok(known);
    }
    referenced(ctx, api, factory)?;
    let collection = created(ctx, Face::Main, Kind::Collection { factory, model: asked.model, renewed })?;
    factory_mut(ctx, api, factory)?.system.keep(asked, collection);
    Ok(collection)
}

/// 工場の方法に貸すオブジェクトの表と呼び出し元のメモリ。
pub(super) fn system<'a>(ctx: &'a mut Ctx<'_, '_, Dwrite>) -> System<'a> {
    let recheck = match ctx.core().code_page {
        CodePage::Western => Recheck::Silent,
        CodePage::Japanese => Recheck::MissingPath,
    };
    let process = ctx.process();
    let (dwrite, _, _, env) = ctx.layers();
    System { table: dwrite, recheck, guest: Guest::new(env, process) }
}

impl SystemTable for Dwrite {
    fn gathered(&mut self, this: ComObject) -> Option<&mut Gathered> {
        match self.objects.kind_mut(this.0)? {
            Kind::Factory(body) => Some(&mut body.system),
            Kind::Format(_) | Kind::Layout(_) | Kind::Sign(_) | Kind::Params(_) | Kind::Substitution(_) | Kind::Interop { .. } | Kind::Fallback { .. } | Kind::Collection { .. } | Kind::Family { .. } | Kind::List { .. } | Kind::Font { .. } | Kind::FontFace { .. } | Kind::File { .. } | Kind::Loader | Kind::Analyzer | Kind::Strings(_) => None,
        }
    }
}

impl Carry<Dwrite> for Gather {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Dwrite>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        const API: &str = "IDWriteFactory::GetSystemFontCollection";
        works(ctx, Work::Format)?;
        let address = match self {
            Self::Collection { factory, asked, error } => {
                if let Some(error) = error {
                    ctx.set_last_error(error)?;
                }
                system_collection(ctx, API, factory.0, asked)?
            }
            Self::Format { factory, collection, family, locale, design } => {
                let collection = match collection {
                    Some(ComObject(collection)) => {
                        referenced(ctx, API, collection)?;
                        collection
                    }
                    None => system_collection(ctx, API, factory.0, Asked::USUAL)?,
                };
                created(ctx, Face::Main, Kind::Format(Format::new(collection, family, locale, design)))?
            }
            Self::Prepared => 0,
        };
        Ok(Carried::Now(address, keep))
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(state("書体の集まりの頼みは後から届かない"))
    }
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

/// 参照を一つ持っている集まり `collection` の家族 `row` を新しく作り、その書体 `look` を返す。家族と集まりの参照は書体が持つものだけになる。
///
/// # 契約
/// - 拒む: 集まりをゲストが多く放して忘れているか、COM の区画を作れなければ `End`
/// - 後: 参照 1 の書体のポインタ。家族と集まりへの呼び手の参照は放す @test(sake::guests dwgdi::the_default_host_matches_windows) @test(sake::guests dwfall::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, u32, (&FamilyRow, Look)) -> Result<u32, End>)]
pub(super) fn lone_font(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, collection: u32, (row, look): (&'static FamilyRow, Look)) -> Result<u32, End> {
    let family = family_made(ctx, api, collection, row)?;
    let font = font_made(ctx, api, (Home { collection, family }, look))?;
    dropped(ctx, api, family)?;
    dropped(ctx, api, collection)?;
    Ok(font)
}

/// 家族 `home` の書体 `look` を新しく作る。
///
/// # 契約
/// - 拒む: 家族か集まりをゲストが多く放して忘れているか、COM の区画を作れなければ `End`
/// - 後: 集まりと家族の参照を一つずつ持つ、参照 1 の書体のポインタ @test(sake::guests dwobj::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, (Home, Look)) -> Result<u32, End>)]
pub(super) fn font_made(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, (home, look): (Home, Look)) -> Result<u32, End> {
    referenced(ctx, api, home.collection)?;
    referenced(ctx, api, home.family)?;
    created(ctx, Face::Main, Kind::Font { home, look })
}
