//! dbghelp (像とシンボルを調べる補助) の関数。

use sake_save::Save;

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake::win::Core;
use sake::win::word::Word;
use sake_imagehlp_core::addresses::{sym_from_addr, sym_function_table_access, sym_get_line_from_addr};
use sake_imagehlp_core::cases::ImagehlpCase;
use sake_imagehlp_core::nt_header::image_nt_header;
use sake_imagehlp_core::pdb::{candidates, directory};
use sake_imagehlp_core::search::{sym_cleanup, sym_get_search_path, sym_get_search_path_w, sym_initialize, sym_initialize_w, sym_set_search_path, sym_set_search_path_w};
use sake_kernel32_core::files::names::NamePage;
use sake_imagehlp_core::stackwalk::{Host, Images, StackWalk64, StackWalkEx, Walking};
use sake_imagehlp_core::symbols::{Debugging, Sessions, sym_get_module_base, sym_get_options, sym_set_options};
use sake_num::{Absent, OrAbsent};
use sake_winapi::alloc::Blocks;
use sake_winapi::step::Halt;
use sake_winfiles::spelled::attributes;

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
static APIS: [Api; 16] = [
    api!(Dbghelp, "StackWalk64", step(walking) StackWalk64<Modules>),
    api!(Dbghelp, "StackWalkEx", step(walking) StackWalkEx<Modules>),
    api!(Dbghelp, "ImageNtHeader", pure(guest) image_nt_header),
    api!(Dbghelp, "SymSetOptions", pure(view) sym_set_options::<View>),
    api!(Dbghelp, "SymGetOptions", pure(view) sym_get_options::<View>),
    api!(Dbghelp, "SymInitialize", pure(view) sym_initialize::<View>),
    api!(Dbghelp, "SymCleanup", pure(view) sym_cleanup::<View>),
    api!(Dbghelp, "SymInitializeW", pure(view) sym_initialize_w::<View>),
    api!(Dbghelp, "SymGetSearchPath", pure(view) sym_get_search_path::<View>),
    api!(Dbghelp, "SymGetSearchPathW", pure(view) sym_get_search_path_w::<View>),
    api!(Dbghelp, "SymSetSearchPath", pure(view) sym_set_search_path::<View>),
    api!(Dbghelp, "SymSetSearchPathW", pure(view) sym_set_search_path_w::<View>),
    api!(Dbghelp, "SymGetModuleBase64", pure(view) sym_get_module_base::<View>),
    api!(Dbghelp, "SymFromAddr", pure(view) sym_from_addr::<View>),
    api!(Dbghelp, "SymGetLineFromAddr64", pure(view) sym_get_line_from_addr::<View>),
    api!(Dbghelp, "SymFunctionTableAccess64", pure(view) sym_function_table_access::<View>),
];

/// `StackWalk64` が借りる読み込んだモジュールの表。
struct Modules;

impl Host for Modules {
    type Images<'a> = Loaded<'a>;
}

/// 読み込んだモジュール。
struct Loaded<'a>(&'a Core);

impl Images for Loaded<'_> {
    fn base_at(&self, at: u32) -> Option<u32> {
        self.0.guest_image_at(at).map(|(base, _, _)| base)
    }
}

/// `StackWalk64` が借りる状態。
fn walking<'a>(ctx: &'a mut Ctx<'_, '_, Dbghelp>) -> Walking<'a, Loaded<'a>> {
    let (process, word) = (ctx.process(), ctx.view().word());
    let (dbghelp, core, env) = ctx.parts();
    Walking { sessions: &dbghelp.symbols, images: Loaded(core), guest: Guest::new(env, process), word }
}

/// シンボルの関数が借りる文脈。
struct View<'a, 'b, 'c>(&'a mut Ctx<'b, 'c, Dbghelp>);

impl Debugging for View<'_, '_, '_> {
    fn sessions(&mut self) -> &mut Sessions {
        &mut self.0.parts().0.symbols
    }

    fn base_at(&mut self, at: u32) -> Option<u32> {
        self.0.core().guest_image_at(at).map(|(base, _, _)| base)
    }

    fn memory(&mut self) -> &mut dyn Blocks {
        self.0
    }

    fn word(&mut self) -> Word {
        self.0.view().word()
    }

    fn symbol_file(&mut self, base: u32, pdb: &[u8], search: &[u8]) -> Result<bool, Halt> {
        // 実行ファイルは C: の直下にある。
        let beside = self.0.core().guest_dll_path(base).map(directory).absent_with(Absent::NotFound, || b"C:\\");
        for candidate in candidates(pdb, beside, search) {
            let Ok(text) = String::from_utf8(candidate) else { return Err(Halt::Refused(ImagehlpCase::SymbolFile.into())) };
            let units: Vec<u16> = text.encode_utf16().collect();
            if attributes(self.0, &units)?.is_ok() {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn names(&mut self) -> NamePage {
        self.0.name_page()
    }

    fn environment(&mut self, name: &[u8]) -> Result<Option<Vec<u8>>, Halt> {
        self.0.environment_value(name)
    }
}

/// シンボルの関数が借りる状態。
const fn view<'a, 'b, 'c>(ctx: &'a mut Ctx<'b, 'c, Dbghelp>) -> View<'a, 'b, 'c> {
    View(ctx)
}

/// 呼んだプロセスのメモリ。
fn guest<'a>(ctx: &'a mut Ctx<'_, '_, Dbghelp>) -> Guest<'a> {
    let process = ctx.process();
    Guest::new(ctx.env(), process)
}
