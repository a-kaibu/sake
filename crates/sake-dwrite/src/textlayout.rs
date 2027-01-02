//! 文字のレイアウト (IDWriteTextLayout) を作る工場の方法と、範囲の方法に貸す表。
//!
//! 範囲と値の決まりは Windows 実機 (guest/dwrange.golden) で測った。全体の形式の方法は [`super::text`] が形式と共に受ける。

use super::api::{created, works};
use super::first::Work;
use super::held::referenced;
use super::layout::state::Layout;
use super::object::{Face, Kind};
use super::Dwrite;
use sake::end::End;
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_dwrite_core::factory::layouts::{Laid, Makes, Table as Formats};
use sake_dwrite_core::format::Format;
use sake_dwrite_core::sign::Signs;
use sake_dwrite_core::layout::calls::{Layouts, Table};
use sake_dwrite_core::touching::Touch;
use sake_save::Save;
use core::fmt::Debug;

impl Table for Dwrite {
    fn layout(&self, this: ComObject) -> Option<&Layout> {
        match self.objects.kind_ref(this.0)? {
            Kind::Layout(layout) => Some(layout),
            Kind::Factory(_) | Kind::Format(_) | Kind::Sign(_) | Kind::Params(_) | Kind::Substitution(_) | Kind::Interop { .. } | Kind::Fallback { .. } | Kind::Collection { .. } | Kind::Family { .. } | Kind::List { .. } | Kind::Font { .. } | Kind::FontFace { .. } | Kind::File { .. } | Kind::Loader | Kind::Analyzer | Kind::Strings(_) => None,
        }
    }

    fn layout_mut(&mut self, this: ComObject) -> Option<&mut Layout> {
        let Some(Kind::Layout(layout)) = self.objects.kind_mut(this.0) else { return None };
        layout.measured = None;
        Some(layout)
    }

    fn holds_collection(&self, this: ComObject) -> bool {
        matches!(self.objects.kind_ref(this.0), Some(Kind::Collection { .. }))
    }
}

impl Signs for Dwrite {
    fn sign(&self, this: ComObject) -> Option<&Layout> {
        match self.objects.kind_ref(this.0)? {
            Kind::Sign(layout) => Some(layout),
            Kind::Factory(_) | Kind::Format(_) | Kind::Layout(_) | Kind::Params(_) | Kind::Substitution(_) | Kind::Interop { .. } | Kind::Fallback { .. } | Kind::Collection { .. } | Kind::Family { .. } | Kind::List { .. } | Kind::Font { .. } | Kind::FontFace { .. } | Kind::File { .. } | Kind::Loader | Kind::Analyzer | Kind::Strings(_) => None,
        }
    }
}

/// 方法に貸すオブジェクトの表と呼び出し元のメモリ。
pub(super) fn layouts<'a>(ctx: &'a mut Ctx<'_, '_, Dwrite>) -> Layouts<'a> {
    let process = ctx.process();
    let (dwrite, _, _, env) = ctx.layers();
    Layouts { table: dwrite, guest: Guest::new(env, process) }
}

/// 作る方法に貸すオブジェクトの表と呼び出し元のメモリ。
pub(super) fn made_layouts<'a>(ctx: &'a mut Ctx<'_, '_, Dwrite>) -> Makes<'a> {
    let process = ctx.process();
    let (dwrite, _, _, env) = ctx.layers();
    Makes { table: dwrite, guest: Guest::new(env, process) }
}

impl Formats for Dwrite {
    fn format(&self, this: ComObject) -> Option<&Format> {
        match self.objects.kind_ref(this.0)? {
            Kind::Format(format) => Some(format),
            Kind::Factory(_) | Kind::Layout(_) | Kind::Sign(_) | Kind::Params(_) | Kind::Substitution(_) | Kind::Interop { .. } | Kind::Fallback { .. } | Kind::Collection { .. } | Kind::Family { .. } | Kind::List { .. } | Kind::Font { .. } | Kind::FontFace { .. } | Kind::File { .. } | Kind::Loader | Kind::Analyzer | Kind::Strings(_) => None,
        }
    }
}

impl Carry<Dwrite> for Laid {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Dwrite>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        const API: &str = "IDWriteFactory::CreateTextLayout";
        let address = match self {
            Self::Layout(layout) => {
                referenced(ctx, API, layout.format.collection)?;
                referenced(ctx, API, layout.factory)?;
                created(ctx, Face::Main, Kind::Layout(layout))?
            }
            Self::Thrown => {
                works(ctx, Work::Throw)?;
                0
            }
            Self::Sign(sign) => return Touch::AddRef(sign).carry(ctx, keep),
            Self::Ellipsis(layout) => {
                referenced(ctx, API, layout.format.collection)?;
                referenced(ctx, API, layout.factory)?;
                created(ctx, Face::Main, Kind::Sign(layout))?
            }
        };
        Ok(Carried::Now(address, keep))
    }

    fn received(arrived: Arrived<'_>) -> Result<u32, End> {
        Touch::received(arrived)
    }
}
