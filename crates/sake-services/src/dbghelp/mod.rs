//! dbghelp (像とシンボルを調べる補助) の関数。

use sake_save::Save;

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake::win::Core;
use sake_imagehlp_core::nt_header::image_nt_header;
use sake_imagehlp_core::symbols::{Images, Sessions, Symbols, sym_cleanup, sym_get_module_base, sym_get_options, sym_initialize, sym_set_options};

/// dbghelp の状態。
#[derive(Debug, Default, Save)]
pub struct Dbghelp {
    symbols: Sessions,
}

sake::win::leaf::leaf!(Dbghelp, Dbghelp);
impl sake::win::ctx::SetsLastError for Dbghelp {}

/// この DLL の関数の表。
static TABLES: &[&[Api]] = &[&APIS];

/// この DLL の関数。処理は sake-imagehlp-core。
static APIS: [Api; 6] = [
    api!(Dbghelp, "ImageNtHeader", pure(guest) image_nt_header),
    api!(Dbghelp, "SymSetOptions", pure(symbols) sym_set_options::<Loaded>),
    api!(Dbghelp, "SymGetOptions", pure(symbols) sym_get_options::<Loaded>),
    api!(Dbghelp, "SymInitialize", pure(symbols) sym_initialize::<Loaded>),
    api!(Dbghelp, "SymCleanup", pure(symbols) sym_cleanup::<Loaded>),
    api!(Dbghelp, "SymGetModuleBase64", pure(symbols) sym_get_module_base::<Loaded>),
];

/// 読み込んだモジュールの表。
struct Loaded<'a>(&'a Core);

impl Images for Loaded<'_> {
    fn base_at(&self, at: u32) -> Option<u32> {
        self.0.guest_image_at(at).map(|(base, _, _)| base)
    }
}

/// シンボルの関数が借りる状態。
fn symbols<'a>(ctx: &'a mut Ctx<'_, '_, Dbghelp>) -> Symbols<'a, Loaded<'a>> {
    let (dbghelp, core, _) = ctx.parts();
    Symbols { sessions: &mut dbghelp.symbols, images: Loaded(core) }
}

/// 呼んだプロセスのメモリ。
fn guest<'a>(ctx: &'a mut Ctx<'_, '_, Dbghelp>) -> Guest<'a> {
    let process = ctx.process();
    Guest::new(ctx.env(), process)
}
