//! dbghelp (像とシンボルを調べる補助) の関数。

use sake_save::Save;

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake::win::Core;
use sake::win::word::Word;
use sake_imagehlp_core::addresses::{sym_from_addr, sym_function_table_access, sym_get_line_from_addr, sym_get_sym_from_addr64};
use sake_imagehlp_core::undname::api::undecorate_symbol_name;
use sake_imagehlp_core::cases::ImagehlpCase;
use sake_imagehlp_core::modinfo::{sym_get_module_info64, sym_load_module64};
use sake_imagehlp_core::modules::{Ansi, EnumerateLoadedModules, Listed, Listing, Wide};
use sake_kernel32_core::codepage::CodePage;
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
static APIS: [Api; 23] = [
    api!(Dbghelp, "StackWalk64", step(walking) StackWalk64<Modules>),
    api!(Dbghelp, "StackWalkEx", step(walking) StackWalkEx<Modules>),
    api!(Dbghelp, "EnumerateLoadedModules64", step(listing) EnumerateLoadedModules<Listings, Ansi>),
    api!(Dbghelp, "EnumerateLoadedModulesW64", step(listing) EnumerateLoadedModules<Listings, Wide>),
    api!(Dbghelp, "EnumerateLoadedModulesEx", step(listing) EnumerateLoadedModules<Listings, Ansi>),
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
    api!(Dbghelp, "SymGetSymFromAddr64", pure(view) sym_get_sym_from_addr64::<View>),
    api!(Dbghelp, "UnDecorateSymbolName", pure(guest) undecorate_symbol_name),
    api!(Dbghelp, "SymLoadModule64", pure(view) sym_load_module64::<View>),
    api!(Dbghelp, "SymGetModuleInfo64", pure(view) sym_get_module_info64::<View>),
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

    fn module_path(&mut self, base: u32) -> Option<Vec<u8>> {
        self.0.module_path_of(base)
    }

    fn file_exists(&mut self, path: &[u8]) -> Result<bool, Halt> {
        let Ok(text) = String::from_utf8(path.to_vec()) else { return Err(Halt::Refused(ImagehlpCase::SymbolFile.into())) };
        let units: Vec<u16> = text.encode_utf16().collect();
        Ok(attributes(self.0, &units)?.is_ok())
    }
}

/// モジュールの列挙の借り方。
struct Listings;

impl sake_imagehlp_core::modules::Host for Listings {
    type Listing<'a> = Enumerating<'a>;
}

/// 列挙が借りる呼び出しの文脈。文脈の寿命の組を隠す。
struct Enumerating<'a>(&'a mut (dyn Running + 'a));

/// 列挙が文脈に頼むもの。
trait Running {
    fn modules(&mut self) -> Result<Vec<Listed>, Halt>;
    fn guest(&mut self) -> Guest<'_>;
    fn word(&mut self) -> Word;
    fn code_page(&mut self) -> CodePage;
}

impl Running for Ctx<'_, '_, Dbghelp> {
    fn modules(&mut self) -> Result<Vec<Listed>, Halt> {
        Ok(self.module_paths()?.into_iter().map(|(base, path)| Listed { base, path }).collect())
    }

    fn guest(&mut self) -> Guest<'_> {
        guest(self)
    }

    fn word(&mut self) -> Word {
        self.view().word()
    }

    fn code_page(&mut self) -> CodePage {
        self.core().code_page
    }
}

impl Listing for Enumerating<'_> {
    fn modules(&mut self) -> Result<Vec<Listed>, Halt> {
        self.0.modules()
    }

    fn guest(&mut self) -> Guest<'_> {
        self.0.guest()
    }

    fn word(&mut self) -> Word {
        self.0.word()
    }

    fn code_page(&mut self) -> CodePage {
        self.0.code_page()
    }
}

fn listing<'a>(ctx: &'a mut Ctx<'_, '_, Dbghelp>) -> Enumerating<'a> {
    Enumerating(ctx)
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
