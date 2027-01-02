//! 書体の家族と一覧と、オブジェクトを渡す頼みの運び方。

use super::font::{Built, built};
use super::held::factory_of;
use super::font::faced;
use core::fmt::Debug;

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_dwrite_core::giving::{Givers, Home, Table, Wanted};
use sake_save::Save;

use super::Dwrite;
use super::api::created;
use super::collection::{family_made, machine};
use super::fonts::{FaceKey, FamilyRow, FontRow, Look};
use super::held::{dropped, referenced};
use super::object::{Face, Kind};
use sake::win::args::ComObject;

/// 参照の失敗に書く名前。
const API: &str = "IDWriteFontCollection";

impl Table for Dwrite {
    fn family(&self, this: ComObject) -> Option<(&'static FamilyRow, Home)> {
        match self.objects.kind_ref(this.0)? {
            Kind::Family { collection, row } => Some((row, Home { collection: *collection, family: this.0 })),
            Kind::Factory(_) | Kind::Format(_) | Kind::Layout(_) | Kind::Sign(_) | Kind::Params(_) | Kind::Substitution(_) | Kind::Interop { .. } | Kind::Fallback { .. } | Kind::Collection { .. } | Kind::List { .. } | Kind::Font { .. } | Kind::FontFace { .. } | Kind::File { .. } | Kind::Loader | Kind::Analyzer | Kind::Strings(_) => None,
        }
    }

    fn listed(&self, this: ComObject) -> Option<(Home, Vec<Look>)> {
        if let Some(Kind::List { home, fonts }) = self.objects.kind_ref(this.0) {
            return Some((*home, fonts.clone()));
        }
        let (row, home) = Table::family(self, this)?;
        Some((home, row.fonts.iter().map(|row| Look { row, added: 0 }).collect()))
    }

    fn font_in(&self, this: ComObject) -> Option<(Look, Home)> {
        match self.objects.kind_ref(this.0)? {
            Kind::Font { home, look } => Some((*look, *home)),
            Kind::Factory(_) | Kind::Format(_) | Kind::Layout(_) | Kind::Sign(_) | Kind::Params(_) | Kind::Substitution(_) | Kind::Interop { .. } | Kind::Fallback { .. } | Kind::Collection { .. } | Kind::Family { .. } | Kind::List { .. } | Kind::FontFace { .. } | Kind::File { .. } | Kind::Loader | Kind::Analyzer | Kind::Strings(_) => None,
        }
    }

    fn face_file(&self, this: ComObject) -> Option<u32> {
        match self.objects.kind_ref(this.0)? {
            Kind::FontFace { face, .. } => Some(face.file),
            Kind::Factory(_) | Kind::Format(_) | Kind::Layout(_) | Kind::Sign(_) | Kind::Params(_) | Kind::Substitution(_) | Kind::Interop { .. } | Kind::Fallback { .. } | Kind::Collection { .. } | Kind::Family { .. } | Kind::List { .. } | Kind::Font { .. } | Kind::File { .. } | Kind::Loader | Kind::Analyzer | Kind::Strings(_) => None,
        }
    }

    fn holds_factory(&self, this: ComObject) -> bool {
        sake_dwrite_core::factory::makers::Table::is_factory(self, this)
    }

    fn file_row(&self, this: ComObject) -> Option<&'static FontRow> {
        sake_dwrite_core::file::calls::Table::file(self, this).map(|(_, row)| row)
    }

    fn holds_file(&self, this: ComObject) -> bool {
        matches!(self.objects.kind_ref(this.0), Some(Kind::File { .. }))
    }

    fn face_key(&self, face: u32) -> Option<FaceKey> {
        match self.objects.kind_ref(face)? {
            Kind::FontFace { face, .. } => Some(face.look.key()),
            Kind::Factory(_) | Kind::Format(_) | Kind::Layout(_) | Kind::Sign(_) | Kind::Params(_) | Kind::Substitution(_) | Kind::Interop { .. } | Kind::Fallback { .. } | Kind::Collection { .. } | Kind::Family { .. } | Kind::List { .. } | Kind::Font { .. } | Kind::File { .. } | Kind::Loader | Kind::Analyzer | Kind::Strings(_) => None,
        }
    }
}

/// 方法に貸すオブジェクトの表と呼び出し元のメモリと機械の書体。
pub(super) fn givers<'a>(ctx: &'a mut Ctx<'_, '_, Dwrite>) -> Givers<'a> {
    let (process, machine) = (ctx.process(), machine(ctx.core().code_page));
    let (dwrite, _, _, env) = ctx.layers();
    Givers { table: dwrite, guest: Guest::new(env, process), machine }
}

/// プロセスで一つの、書体のファイルの読み手。無ければ作る (DLL 自身の参照を一つ持つ)。
fn loader(ctx: &mut Ctx<'_, '_, Dwrite>) -> Result<u32, End> {
    if let Some(loader) = ctx.dll().loader {
        return Ok(loader);
    }
    let loader = created(ctx, Face::Main, Kind::Loader)?;
    ctx.dll_mut().loader = Some(loader);
    Ok(loader)
}

/// 集まりと家族の参照を一つずつ足して、`kind` の書体か一覧を作る。
fn homed(ctx: &mut Ctx<'_, '_, Dwrite>, home: Home, kind: Kind) -> Result<u32, End> {
    referenced(ctx, API, home.collection)?;
    referenced(ctx, API, home.family)?;
    created(ctx, Face::Main, kind)
}

impl Carry<Dwrite> for Wanted {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Dwrite>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        let address = match self {
            Self::Held(object) => {
                referenced(ctx, API, object)?;
                object
            }
            Self::Strings(texts) => created(ctx, Face::Main, Kind::Strings(texts))?,
            Self::Family { collection, row } => family_made(ctx, API, collection, row)?,
            Self::Font { home, look } => homed(ctx, home, Kind::Font { home, look })?,
            Self::List { home, fonts } => homed(ctx, home, Kind::List { home, fonts })?,
            Self::Found { collection, row, look } => {
                let family = family_made(ctx, API, collection, row)?;
                let home = Home { collection, family };
                let font = homed(ctx, home, Kind::Font { home, look })?;
                dropped(ctx, API, family)?;
                font
            }
            Self::Face { collection, look } => {
                let factory = factory_of(ctx, API, collection)?;
                faced(ctx, API, factory, look)?
            }
            Self::Made { factory, file, look, kind } => built(ctx, factory, Built { file, look, kind })?,
            Self::Loader => {
                let loader = loader(ctx)?;
                referenced(ctx, API, loader)?;
                loader
            }
        };
        Ok(Carried::Now(address, keep))
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(state("オブジェクトを渡す頼みは後から届かない"))
    }
}
