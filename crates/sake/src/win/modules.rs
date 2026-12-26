//! DLL の読み込み: 実行ファイルと同じ所の DLL ([`crate::run::Library`]) を、import の名前で探して
//! 置き、import を export へ結び、初期化の関数 (DllMain) を呼ぶ順を持つ。
//!
//! 探す順は Windows と同じく、KnownDLLs に載る DLL はいつも OS のもの (sake では互換層の関数の
//! 表)、それ以外は実行ファイルと同じ所が先で、無ければ OS のもの。読み込みは依存の先から順に
//! 終え、その順 (初期化の順) に DLL_PROCESS_ATTACH を知らせる。DLL_THREAD_ATTACH はファイルを置いた順
//! (import を幅優先で辿った順) に知らせる。終わるときは初期化の逆の順に知らせる。実行ファイルの TLS の関数は、初めも終わりも DLL の後 (Windows 実機の順)。

use sake_num::{Absent, OrAbsent as _};
use sake_save::{Input, LoadError, Save, Writer};
use sake_save::shape::{Shape, Shapes};
use std::borrow::Cow;

use super::*;
use crate::pe::{Export, Exports};

/// KnownDLLs (32 ビットのプロセス): 実行ファイルと同じ所に同じ名前の DLL があっても、OS のものを使う。
const KNOWN_DLLS: [&str; 34] = [
    "advapi32.dll", "clbcatq.dll", "combase.dll", "comdlg32.dll", "coml2.dll", "difxapi.dll", "gdi32.dll", "gdi32full.dll",
    "gdiplus.dll", "imagehlp.dll", "imm32.dll", "kernel32.dll", "kernelbase.dll", "msctf.dll", "msvcp_win.dll", "msvcrt.dll",
    "normaliz.dll", "nsi.dll", "ntdll.dll", "ole32.dll", "oleaut32.dll", "psapi.dll", "rpcrt4.dll", "sechost.dll",
    "setupapi.dll", "shcore.dll", "shell32.dll", "shlwapi.dll", "ucrtbase.dll", "user32.dll", "win32u.dll", "wldap32.dll",
    "ws2_32.dll", "wow64.dll",
];

/// Windows 実機 (808、Windows 11 26300) で 32 ビットのプロセスが名前だけで探す C:\Windows\SysWOW64 と C:\Windows に
/// ある DLL のファイルの名前 (小文字、一行に一つ、バイト順、2364 個)。docs/measured/kernel32.md の「実在する DLL の一覧」。
const SYSTEM_DLLS: &str = include_str!("system_dlls.txt");

/// 同じ所にある、拡張子が .dll でない読み込めるファイル ([`LISTED_EXTENSIONS`] の .dll の他) の名前 (小文字、一行に一つ、
/// バイト順、53 個)。docs/measured/kernel32.md の「実在する DLL の一覧」。
const SYSTEM_MODULES: &str = include_str!("system_modules.txt");

/// 一覧 ([`SYSTEM_DLLS`] と [`SYSTEM_MODULES`]) を測った拡張子。他の拡張子の名前は、無いことを一覧から言えない。
const LISTED_EXTENSIONS: [&str; 8] = ["dll", "ax", "acm", "cpl", "drv", "ocx", "tsp", "ime"];

/// 名前の DLL が Windows 実機のシステムのディレクトリに無いことの証。[`Windows::absent_dll`] だけが作り、
/// LoadLibrary の ERROR_MOD_NOT_FOUND はこれを受け取る関数だけが返す (実在する DLL を「無い」と答えない)。
#[derive(Debug)]
pub struct AbsentDll(());

/// 読み込んだ DLL。
#[derive(Debug, Save)]
pub(super) struct Module {
    /// ファイルの名前 (小文字、拡張子つき)。
    #[save(1)]
    pub(super) name: String,
    /// ゲストから見えるパス (大文字と小文字は元のまま)。
    #[save(2)]
    pub(super) path: String,
    /// 置いた基底。
    #[save(3)]
    pub(super) base: u32,
    /// イメージの大きさ (バイト)。
    #[save(4)]
    pub(super) size: u32,
    /// 初期化の関数のアドレス。無ければ `None`。
    #[save(5)]
    pub(super) entry: Option<u32>,
    /// export。
    #[save(6)]
    exports: Exports,
    /// 資源のディレクトリがある。
    #[save(7)]
    pub(super) resources: crate::win::resources::ModuleResources,
    /// 例外のハンドラとして呼んでよい関数 (SafeSEH)。
    #[save(8)]
    pub(super) handlers: crate::pe::Handlers,
    /// スレッドの初めと終わり (DLL_THREAD_ATTACH・DLL_THREAD_DETACH) を初期化の関数に知らせる
    /// (`DisableThreadLibraryCalls` で知らせなくなる)。
    #[save(9)]
    pub(super) thread_calls: bool,
    /// 置いた順の番号 (1 から。0 はまだつけていない。スレッドの初めの知らせは、初期化の順でなくこの順)。
    #[save(10)]
    placed: u32,
    /// 起動のときに読み込んだか、C のランタイム ([`table_runtime`] を除く) か、COM が使っていて、プロセスの終わりまで放さない。
    #[save(11)]
    pub(super) pinned: bool,
    /// 実行中に読み込んだ数から `FreeLibrary` で放した数を引いた数。
    #[save(12)]
    pub(super) loads: u32,
    /// import するゲストの DLL の名前。
    #[save(13)]
    pub(super) needs: Vec<String>,
    /// 実行中の読み込みで新しく読み込んだものとした表の DLL の名前 (外すときに数を戻す)。
    #[save(14)]
    tables: Vec<String>,
    /// x64 のコードの DLL (初期化の関数も x64 で呼ぶ)。
    #[save(15, absent = false)]
    pub(super) wide: bool,
}

/// 実行中に読んだゲストの DLL: ゲストから見えるパスと中身。
#[derive(Debug, Save)]
pub(super) struct Plug {
    /// ゲストから見えるパス (大文字と小文字は元のまま)。
    #[save(1)]
    pub(super) path: String,
    /// ファイルの中身。
    #[save(2)]
    pub(super) bytes: std::rc::Rc<[u8]>,
}

impl Module {
    /// export の表。
    pub(super) const fn exports(&self) -> &Exports {
        &self.exports
    }
}

/// 読み込める DLL の中身 (名前は小文字、拡張子つき)。
pub(super) type Libraries = BTreeMap<String, Library>;

/// 読み込める DLL 一つ: ゲストから見えるパス (GetModuleFileNameA) と中身。
#[derive(Debug, Save)]
pub(super) struct Library {
    #[save(1)]
    path: String,
    #[save(2)]
    bytes: Contents,
}

/// 読み込める DLL の中身。
#[derive(Debug, Save)]
enum Contents {
    /// sake の C のランタイム (全プロセスで共有する、実行ファイルに埋め込んだ中身)。
    #[save(1)]
    Runtime(#[save(1)] Embedded),
    /// 実行ファイルの横の DLL (呼び出し元が読んだ中身を写さずに分け持つ)。
    #[save(2)]
    Beside(#[save(1)] std::rc::Rc<[u8]>),
}

/// ビルドに埋め込んだ中身。置いたイメージと食い違わないように、書いたビルドの中身のまま保存する。
#[derive(Debug)]
enum Embedded {
    /// このビルドのもの。
    Built(&'static [u8]),
    /// 保存から読んだ、書いたビルドのもの。
    Loaded(std::rc::Rc<[u8]>),
}

impl Save for Embedded {
    fn save(&self, out: &mut Writer) {
        match self {
            Embedded::Built(bytes) => u8::save_all(bytes.iter(), out),
            Embedded::Loaded(bytes) => bytes.save(out),
        }
    }

    fn load(input: Input<'_>) -> Result<Embedded, LoadError> {
        Save::load(input).map(Embedded::Loaded)
    }

    fn shape(shapes: &Shapes) -> Shape {
        <std::rc::Rc<[u8]>>::shape(shapes)
    }
}

impl Contents {
    /// 中身のバイト列。
    ///
    /// # 契約
    /// - 後: 中身のバイト列 (写さない) @test(sake::dll dll::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (返すだけ)
    fn bytes(&self) -> &[u8] {
        match self {
            Contents::Runtime(Embedded::Built(bytes)) => bytes,
            Contents::Runtime(Embedded::Loaded(bytes)) | Contents::Beside(bytes) => bytes,
        }
    }
}

/// sake の C のランタイムを置いたことにする所 (Windows の 32 ビットのシステムの DLL と同じ)。
const SYSTEM_DIR: &str = "C:\\Windows\\System32\\";
/// 名前で探して見つけた DLL のパスの、システムのディレクトリの綴り。
const SEARCHED_DIR: &str = "C:\\Windows\\SYSTEM32\\";

/// WebBrowser の部品 (CLSID Shell.Explorer) を持つ Windows の DLL の名前。
const WEB_BROWSER_DLL: &str = "ieframe.dll";

/// Windows が覚えている kernelbase.dll のパス (大文字の綴り、guest/loadexw.golden の start.kernelbase.dll)。
pub(in crate::win) const KERNELBASE_PATH: &str = r"C:\Windows\System32\KERNELBASE.dll";

/// sake の C のランタイムの DLL の中身。KnownDLLs と同じく、実行ファイルと同じ所の同じ名前の
/// DLL より先に使う。
pub(super) fn runtime(name: &str) -> Option<&'static [u8]> {
    sake_crt::RUNTIMES.iter().find(|(runtime, _)| *runtime == name).map(|(_, bytes)| *bytes)
}

/// ゲストの DLL `name` が、互換層の表にもある名前の C のランタイム (quartz.dll) か。Windows ではプロセスが頼んだときだけ
/// 読み込まれる DLL なので、一緒に読み込まれる DLL と最後のエラーは表の DLL と同じに決まり、全て放せば外れる。
///
/// # 契約
/// - 後: [`runtime`] にも [`api::Dll::named`] にもある名前なら真 @test(sake::guests loadpairs::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はどの文字列でも (探すだけ)
pub(super) fn table_runtime(name: &str) -> bool {
    runtime(name).is_some() && api::Dll::named(name).is_some()
}

/// 読み込める DLL: 実行ファイルと同じ所の DLL と、sake の C のランタイム (同じ名前なら C のランタイム)。
pub(super) fn libraries(beside: &[crate::run::Library<'_>]) -> Libraries {
    let mut libraries: Libraries = beside
        .iter()
        .map(|library| (file_name(library.name).into_owned(), Library { path: ["C:\\", library.name].concat(), bytes: Contents::Beside(std::rc::Rc::clone(&library.bytes)) }))
        .collect();
    for (name, bytes) in sake_crt::RUNTIMES {
        let path = match name {
            "kernelbase.dll" => KERNELBASE_PATH.to_owned(),
            // KnownDLLs に無い DLL は、名前で探したディレクトリの綴りになる (guest/loadquartz.golden)。
            _ if table_runtime(name) => [SEARCHED_DIR, name].concat(),
            _ => [SYSTEM_DIR, name].concat(),
        };
        libraries.insert(name.to_owned(), Library { path, bytes: Contents::Runtime(Embedded::Built(bytes)) });
    }
    libraries
}

/// 拡張子の無いモジュールの名前に足す拡張子。
const DLL_SUFFIX: &str = ".dll";

/// import に書かれたモジュールの名前を、探すときの名前 (小文字、拡張子が無ければ `.dll`) にする。
///
/// # 契約
/// - 後: 小文字にし、拡張子が無ければ `.dll` を足した名前。もうその形なら `module` を借りる (文字列を確保しない) @test(a_search_name_is_borrowed_when_already_in_shape)
pub(super) fn file_name(module: &str) -> Cow<'_, str> {
    let dotted = module.contains('.');
    if dotted && !module.bytes().any(|byte| byte.is_ascii_uppercase()) {
        return Cow::Borrowed(module);
    }
    let mut name = String::with_capacity(module.len().saturating_add(DLL_SUFFIX.len()));
    name.push_str(module);
    name.make_ascii_lowercase();
    if !dotted {
        name.push_str(DLL_SUFFIX);
    }
    name.into()
}

/// アドレス `at` を含む最初のイメージの基底・RVA・記録。範囲は [基底, 基底 + 大きさ)。
///
/// # 契約
/// - 拒む: どの範囲にも入らなければ None
/// - 後: 含む最初のイメージの基底・RVA・記録。無ければ `None`。範囲はアドレス 0 へ折り返さない @test(first_guest_image_contains_only_its_mapped_span)
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
fn containing_image<T, I: IntoIterator<Item = (u32, u32, T)>>(at: u32, images: I) -> Option<(u32, u32, T)> {
    images.into_iter().find_map(|(base, size, record)| {
        let rva = at.checked_sub(base)?;
        (rva < size).then_some((base, rva, record))
    })
}

impl Windows {
    /// `module` をゲストの DLL として読むか: sake の C のランタイム ([`sake_crt::RUNTIMES`]) か、
    /// 実行ファイルと同じ所の DLL (KnownDLLs と、同じ所に無い DLL は互換層の関数の表)。
    pub(super) fn known_dll(name: &str) -> bool {
        KNOWN_DLLS.contains(&name) && runtime(name).is_none()
    }

    /// 名前 (拡張子つき、大文字と小文字を区別しない) の DLL が Windows 実機のシステムのディレクトリに無いなら、その証。
    ///
    /// # 契約
    /// - 拒む: [`SYSTEM_DLLS`] か [`SYSTEM_MODULES`] の行にある名前 (Windows では読める DLL) と、一覧を測っていない拡張子の名前は `None`
    /// - 後: 拡張子が無いか [`LISTED_EXTENSIONS`] で、どちらの行にも無い名前だけ証を返す @test(system_dlls_are_the_measured_sorted_names) @test(system_modules_cover_the_measured_extensions)
    #[must_use]
    pub fn absent_dll(name: &str) -> Option<AbsentDll> {
        let listed = name.rsplit_once('.').is_none_or(|(_, extension)| LISTED_EXTENSIONS.iter().any(|listed| listed.eq_ignore_ascii_case(extension)));
        (listed && !Self::present_dll(name)).then_some(AbsentDll(()))
    }

    /// 名前 (大文字と小文字を区別しない、拡張子つき) の DLL が Windows 実機のシステムのディレクトリに在ると測ったか。
    ///
    /// # 契約
    /// - 後: [`SYSTEM_DLLS`] か [`SYSTEM_MODULES`] の行にある名前だけ真 (一覧を測っていない拡張子の名前は偽) @test(system_dlls_are_the_measured_sorted_names) @test(system_modules_cover_the_measured_extensions)
    pub(in crate::win) fn present_dll(name: &str) -> bool {
        SYSTEM_DLLS.lines().chain(SYSTEM_MODULES.lines()).any(|line| line.eq_ignore_ascii_case(name))
    }

    /// ゲストの DLL (C のランタイムか、KnownDLLs でない名前) で、中身があるか既に読み込んだか。
    pub(super) fn beside_exe(&self, module: &str) -> bool {
        let name = file_name(module);
        let guest = runtime(&name).is_some() || !KNOWN_DLLS.contains(&name.as_ref());
        guest && (self.core.libraries.contains_key(name.as_ref()) || self.core.modules.iter().any(|loaded| loaded.name == name))
    }

    /// import `imports` のうち、実行ファイルと同じ所の DLL の名前 (重ならず、現れた順)。
    ///
    /// # 契約
    /// - 後: [`Windows::beside_exe`] の DLL の import のモジュールの名前を、重ならないように現れた順に @test(sake::dll dll::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    pub(super) fn beside_exe_imports(&self, imports: &[crate::pe::Import]) -> Vec<String> {
        let mut needed: Vec<String> = Vec::new();
        for import in imports {
            if self.beside_exe(&import.module) && !needed.iter().any(|known| **known == *import.module) {
                needed.push(import.module.as_ref().to_owned());
            }
        }
        needed
    }

    /// `module` (実行ファイルと同じ所の DLL) と、その依存を読み込む。`chain` は読み込みの途中の DLL。x64 のプロセスは PE32+ の DLL と、x64 の C のランタイムを読み込む。
    ///
    /// # 契約
    /// - 拒む: 依存が輪になるか、プロセスの幅でない・扱わない DLL か、置けなければ `End`
    /// - 後: 読み込んでいなければ、依存の後に読み込んだ DLL の一覧に並べる @test(sake::dll dll::the_default_host_matches_windows) @test(sake::guests x64load::the_default_host_matches_windows)
    /// - 変える: self, env
    /// - 失敗: 変えうる self, env — 途中まで置いて止まる
    pub(super) fn load_library(&mut self, env: &mut Env<'_>, module: &str, chain: &mut Vec<String>) -> Result<(), End> {
        let name = file_name(module);
        if self.core.modules.iter().any(|loaded| loaded.name == name) {
            return Ok(());
        }
        let name = name.into_owned();
        // x64 のプロセスでも、sake の C のランタイムの他の DLL (kernelbase.dll など) は隠れた 32 ビットの側が使う 32 ビットの版。
        // msvcrt.dll と実行ファイルと同じ所の DLL は、プログラムの使う x64 の版を読む。
        if self.is_wide() && name == super::win64::MSVCRT {
            return self.load_wide_runtime(env, &name, sake_crt::MSVCRT64, Self::bind64);
        }
        if self.is_wide() && self.core.libraries.get(&name).is_some_and(|library| matches!(library.bytes, Contents::Beside(_))) {
            return self.load_library_as::<u64>(env, name, chain, Self::bind64);
        }
        self.load_library_as::<u32>(env, name, chain, Self::bind)
    }

    /// 番地の幅が `A` の DLL `name` を読み込む ([`Windows::load_library`])。
    fn load_library_as<A: crate::pe::Width>(&mut self, env: &mut Env<'_>, name: String, chain: &mut Vec<String>, bind: fn(&mut Windows, &Import) -> Result<u32, End>) -> Result<(), End> {
        if chain.contains(&name) {
            return Err(End::Unsupported(Unsupported::ImportCycle(name)));
        }
        let library = self.core.libraries.get(&name).ok_or(state("読み込む DLL の中身が無い"))?;
        if matches!(library.bytes, Contents::Runtime(_)) && self.own.kernel32.handed_out(kernel32::library::module_stem(&name)) {
            return Err(api::unsupported("LoadLibraryA", crate::win::cases::Kernel32Case::RuntimeAfterHandle));
        }
        let image = match crate::pe::parse_dll::<A>(library.bytes.bytes()) {
            Ok(image) => image,
            Err(crate::pe::PeError::Unsupported(feature)) => return Err(End::Unsupported(Unsupported::Image(feature))),
            Err(error @ (crate::pe::PeError::Truncated(_) | crate::pe::PeError::Malformed(_))) => return Err(End::BadImage(error)),
        };
        if image.tls.is_some() {
            return Err(End::Unsupported(Unsupported::DllTls(name)));
        }
        let path = library.path.clone();
        chain.push(name.clone());
        let needed = self.beside_exe_imports(&image.imports);
        for dependency in &needed {
            self.load_library(env, dependency, chain)?;
        }
        chain.pop();
        let before = table_runtime(&name).then(|| self.own.kernel32.imported_tables());
        let module = self.place_module(env, image, bind, name.clone(), path)?;
        if let Some(before) = before {
            // sake の DLL が何を import するかは Windows の DLL と違う。Windows で一緒に読み込まれる DLL は、名前から決まる ([`super::companions::closure`])。
            let own = self.own.kernel32.release_imports(&before);
            self.own.kernel32.drop_tables(&own);
            self.imported_table(&name);
        }
        self.core.modules.push(Module { needs: needed, ..module });
        Ok(())
    }

    /// `image` を置き、読み込んだ DLL の一覧に並べる形にする (import する DLL は無し)。x64 かはイメージの番地の幅。
    ///
    /// # 契約
    /// - 拒む: 置けなければ `End`
    /// - 後: 置いた番地と大きさ、入口、export を持つ @test(sake::dll dll::the_default_host_matches_windows) @test(sake::guests x64crt::the_default_host_matches_windows)
    /// - 変える: self, env
    /// - 失敗: 変えうる self, env — 途中まで置いて止まる
    fn place_module<A: crate::pe::Width>(&mut self, env: &mut Env<'_>, mut image: crate::pe::Image<A>, bind: fn(&mut Windows, &Import) -> Result<u32, End>, name: String, path: String) -> Result<Module, End> {
        let exports = core::mem::take(&mut image.exports);
        let handlers = core::mem::take(&mut image.handlers);
        let resources = crate::win::resources::ModuleResources::hold_resources(core::mem::take(&mut image.resources));
        let (entry, size) = (image.entry, image.size());
        let base = self.place_image(env, image, bind)?.base;
        let entry = entry.map(|rva| base.wrapping_add(rva).get());
        Ok(Module { name, path, base: base.get(), size, entry, exports, resources, handlers, thread_calls: true, placed: 0, pinned: true, loads: 0, needs: Vec::new(), tables: Vec::new(), wide: A::BYTES == 8 })
    }

    /// x64 の C のランタイム `name` (中身は `bytes`) を置いて読み込んだ DLL に並べる。初期化の関数は、ほかの DLL と同じ知らせで呼ぶ。
    ///
    /// # 契約
    /// - 拒む: DLL を読めないか、置けなければ `End`
    /// - 後: `name` の export を引ける @test(sake::guests x64crt::the_default_host_matches_windows)
    /// - 変える: self, env
    /// - 失敗: 変えうる self, env — 途中まで置いて止まる
    pub(super) fn load_wide_runtime(&mut self, env: &mut Env<'_>, name: &str, bytes: &[u8], bind: fn(&mut Windows, &Import) -> Result<u32, End>) -> Result<(), End> {
        let image = crate::pe::parse_dll::<u64>(bytes).map_err(End::BadImage)?;
        let module = self.place_module(env, image, bind, name.to_owned(), [SYSTEM_DIR, name].concat())?;
        self.core.modules.push(module);
        Ok(())
    }

    /// 新しく読み込んだ (番号のまだ無い) DLL に、置いた順の番号をつける。Windows は `roots` を順に置き、その後、置いた順に
    /// それぞれの import する DLL を置く (幅優先。Windows は import する DLL のファイルを並べて読み、並べた DLL どうしの順は動かすたびに変わる)。
    /// つけた番号がそのまま辿る順の列になる。
    ///
    /// # 契約
    /// - 拒む: 番号があふれれば内部の不変条件の違反
    /// - 後: 新しい DLL の番号は前からの DLL の番号より大きく、`roots` から幅優先の順 @test(sake::guests loadplug::the_default_host_matches_windows) @test(sake::guests tls::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 番号をつける途中で止まる
    pub(super) fn number_placed<'a>(&mut self, roots: impl Iterator<Item = &'a str>) -> Result<(), End> {
        let mut open = self.last_placed();
        for root in roots {
            self.number_next(self.core.modules.iter().position(|loaded| loaded.name == root))?;
        }
        while open < self.last_placed() {
            open = open.saturating_add(1);
            self.number_needs(open)?;
        }
        Ok(())
    }

    /// 最後につけた、置いた順の番号。
    fn last_placed(&self) -> u32 {
        self.core.modules.iter().map(|loaded| loaded.placed).max().absent(Absent::Empty, 0)
    }

    /// 番号 `placed` の DLL の import するゲストの DLL に、import の順に番号をつける。
    ///
    /// # 契約
    /// - 拒む: 番号があふれれば内部の不変条件の違反
    /// - 後: 番号 `placed` の DLL の import する DLL の全てに番号がある @test(sake::guests loadplug::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 番号をつける途中で止まる
    ///
    /// 篩型で絞らない: 番号はどの値でも (無い番号は何もしない)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<(), End>)]
    fn number_needs(&mut self, placed: u32) -> Result<(), End> {
        let Some(at) = self.core.modules.iter().position(|loaded| loaded.placed == placed) else { return Ok(()) };
        let count = self.core.modules.get(at).map(|loaded| loaded.needs.len()).absent(Absent::PastEnd, 0);
        for import in 0..count {
            let name = self.core.modules.get(at).and_then(|loaded| loaded.needs.get(import));
            let needed = name.and_then(|name| self.core.modules.iter().position(|loaded| loaded.name == *name));
            self.number_next(needed)?;
        }
        Ok(())
    }

    /// 並びの `at` 番目の DLL に番号が無ければ、最後の番号の次をつける。
    #[flux_rs::spec(fn(&mut Self, Option<usize>) -> Result<(), End>)]
    fn number_next(&mut self, at: Option<usize>) -> Result<(), End> {
        let next = self.last_placed().checked_add(1).ok_or(state("DLL を置いた順の番号があふれた"))?;
        if let Some(module) = at.and_then(|at| self.core.modules.get_mut(at)).filter(|module| module.placed == 0) {
            module.placed = next;
        }
        Ok(())
    }

    /// WebBrowser の部品 (guest/crt/sakeweb.c) を作る関数の番地。読み込んでいなければ、Windows の部品の DLL の名前とパスで読み込む。
    ///
    /// # 契約
    /// - 拒む: DLL を置けなければ `End`
    /// - 後: 部品の DLL を読み込んだ状態にして、その CreateWebBrowser の番地 @test(sake::guests webhost::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — 置く途中で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (置いた先の表の値)
    #[flux_rs::spec(fn(&mut Self, &mut Env) -> Result<u32, End>)]
    pub(super) fn web_browser_maker(&mut self, env: &mut Env<'_>) -> Result<u32, End> {
        if !self.core.modules.iter().any(|loaded| loaded.name == WEB_BROWSER_DLL) {
            let library = Library { path: format!("{SYSTEM_DIR}{WEB_BROWSER_DLL}"), bytes: Contents::Runtime(Embedded::Built(sake_crt::WEB_BROWSER)) };
            let beside = self.core.libraries.insert(WEB_BROWSER_DLL.to_owned(), library);
            let loaded = self.load_library(env, WEB_BROWSER_DLL, &mut Vec::new());
            self.core.libraries.remove(WEB_BROWSER_DLL);
            if let Some(beside) = beside {
                self.core.libraries.insert(WEB_BROWSER_DLL.to_owned(), beside);
            }
            loaded?;
        }
        self.export(WEB_BROWSER_DLL, &Symbol::Name("CreateWebBrowser".to_owned()))
    }

    /// 実行中に読んだゲストの DLL `found` と、`root` が import する読み込んでいないゲストの DLL を、依存の先から置く。`altered` なら実行ファイルと同じ所の DLL は使わない。
    ///
    /// # 契約
    /// - 拒む: [`Windows::load_library`] の拒むもの
    /// - 後: 新しく置いた DLL の名前を初期化の順に返す。C のランタイム ([`table_runtime`] を除く) の他は放せる DLL で、`root` の読み込んだ数は 1。新しく読み込んだ表の DLL は数で持つ @test(sake::guests loadplug::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — 置く途中で止まる
    pub(super) fn place_plugs(&mut self, env: &mut Env<'_>, root: &str, found: BTreeMap<String, Plug>, altered: bool) -> Result<Vec<String>, End> {
        let first = self.core.modules.len();
        let mut shelf = core::mem::take(&mut self.core.libraries);
        let mut usable = Libraries::new();
        let mut aside = Libraries::new();
        while let Some((name, library)) = shelf.pop_first() {
            let hidden = found.contains_key(&name) || (altered && matches!(library.bytes, Contents::Beside(_)));
            if hidden { &mut aside } else { &mut usable }.insert(name, library);
        }
        let brought: Vec<String> = found.keys().cloned().collect();
        usable.extend(found.into_iter().map(|(name, plug)| (name, Library { path: plug.path, bytes: Contents::Beside(plug.bytes) })));
        self.core.libraries = usable;
        let before: Vec<String> = self.own.kernel32.imported_tables();
        self.load_library(env, root, &mut Vec::new())?;
        self.number_placed(std::iter::once(root))?;
        for name in &brought {
            self.core.libraries.remove(name);
        }
        self.core.libraries.append(&mut aside);
        let tables = self.own.kernel32.release_imports(&before);
        let mut placed = Vec::new();
        for module in self.core.modules.iter_mut().skip(first) {
            module.pinned = runtime(&module.name).is_some() && !table_runtime(&module.name);
            if module.name == root {
                module.loads = 1;
                module.tables.clone_from(&tables);
            }
            placed.push(module.name.clone());
        }
        Ok(placed)
    }

    /// sake の C のランタイムの DLL `module` の export `symbol` の番地。読み込んでいなければ先に置く。
    ///
    /// # 契約
    /// - 拒む: 置けないか、export が無ければ `End`
    /// - 後: `module` は読み込んであり、プロセスの終わりまで放さない。初期化の関数を持たない DLL だけに使う @test(sake::guests comgraph::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — 置いた後で止まる
    ///
    /// 篩型で絞らない: 名前はどの文字列でも (探すだけ)
    #[flux_rs::spec(fn(&mut Self, &mut Env, &str, &str) -> Result<u32, End>)]
    pub(super) fn runtime_export(&mut self, env: &mut Env<'_>, module: &str, symbol: &str) -> Result<u32, End> {
        let fresh = !self.core.modules.iter().any(|loaded| loaded.name == module);
        if fresh {
            let placed = self.place_plugs(env, module, BTreeMap::new(), false)?;
            if self.core.modules.iter().any(|loaded| placed.contains(&loaded.name) && loaded.entry.is_some()) {
                return Err(state("読み込みの知らせの要るランタイム"));
            }
        }
        // COM が持つので、ゲストが FreeLibrary で放しても外れない。何が読み込まれているかは COM の動作の印 ([`super::companions::Deed`]) が表す。
        let held = self.core.modules.iter_mut().find(|loaded| loaded.name == module).ok_or(state("置いたランタイムが無い"))?;
        held.pinned = true;
        let tables = if fresh { core::mem::take(&mut held.tables) } else { Vec::new() };
        if fresh {
            // COM はクラスの登録にあるパスで読み込む。
            held.path = [SYSTEM_DIR, module].concat();
        }
        self.own.kernel32.drop_tables(&tables);
        self.export(module, &Symbol::Name(symbol.to_owned()))
    }

    /// 実行中に置いたゲストの DLL `name` を外す。
    ///
    /// # 契約
    /// - 拒む: 読み込んでいなければ内部の不変条件の違反、外せなければ `End`
    /// - 後: イメージのマッピングと確保の記録と書き換えたページの記録を消し、モジュールの並びから外し、新しく読み込んだ表の DLL の数を戻す @test(sake::guests loadplug::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — 並びから外した後で止まる
    pub(super) fn remove_plug(&mut self, env: &mut Env<'_>, name: &str) -> Result<(), End> {
        let index = self.core.modules.iter().position(|loaded| loaded.name == name).ok_or(state("外す DLL が無い"))?;
        let module = self.core.modules.remove(index);
        self.own.kernel32.drop_tables(&module.tables);
        let end = module.base.saturating_add(module.size);
        self.core.patched_pages.retain(|page| !(module.base..end).contains(page));
        self.release(env, Va::new(module.base))
    }

    /// アドレス `at` を含むイメージ (実行ファイルか読み込んだ DLL) の印が、そこを例外のハンドラとして
    /// 呼ぶのを許すか。どのイメージにも無ければ許す。
    ///
    /// # 契約
    /// - 後: 含むイメージがあればその印 ([`crate::pe::Handlers::allow`]) の答え、無ければ真 @test(sake::guests sehunhandled::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    pub(super) fn image_allows(&self, at: u32) -> bool {
        self.core.guest_image_at(at).is_none_or(|(_, rva, handlers)| handlers.allow(rva))
    }

    /// 読み込んだ DLL `module` の export `symbol` のアドレス。転送なら転送先を引く。
    #[flux_rs::spec(fn(&mut Self, &str, &Symbol) -> Result<u32, End>)]
    pub(super) fn export(&mut self, module: &str, symbol: &Symbol) -> Result<u32, End> {
        let missing = || {
            let symbol = match symbol {
                Symbol::Name(text) => text.clone(),
                Symbol::Ordinal(ordinal) => format!("#{ordinal}"),
            };
            End::Unsupported(Unsupported::MissingExport { module: file_name(module).into_owned(), symbol })
        };
        self.find_export(module, symbol)?.ok_or_else(missing)
    }

    /// 読み込んだ DLL `module` の export `symbol` のアドレス。無ければ `None`。転送なら転送先を引く。
    ///
    /// # 契約
    /// - 拒む: 読み込んでいない DLL、または転送先を引けなければ `End`
    /// - 後: export のアドレス (転送なら転送先のアドレス)、無い export は `None` @test(sake::guests modules::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 転送先の入口を作った後で止まりうる
    ///
    /// 篩型で絞らない: 整数を受け取らず、返す番地はどの値でも (探すだけ)
    #[flux_rs::spec(fn(&mut Self, &str, &Symbol) -> Result<Option<u32>, End>)]
    pub(super) fn find_export(&mut self, module: &str, symbol: &Symbol) -> Result<Option<u32>, End> {
        let name = file_name(module);
        let loaded = self.core.modules.iter().find(|loaded| loaded.name == name).ok_or(state("読み込んでいない DLL の export"))?;
        let found = match symbol {
            Symbol::Name(text) => loaded.exports.by_name(text),
            Symbol::Ordinal(ordinal) => loaded.exports.by_ordinal(u32::from(*ordinal)),
        };
        match found.cloned() {
            None => Ok(None),
            Some(Export::Code(rva)) => Ok(Some(loaded.base.wrapping_add(rva))),
            Some(Export::Forward(target)) => self.forward(&target).map(Some),
        }
    }

    /// 実行ファイル自身の export `symbol` のアドレス。無ければ `None`。転送なら転送先を引く。
    ///
    /// # 契約
    /// - 拒む: 転送先を引けなければ `End`
    /// - 後: 実行ファイルの export のアドレス (転送なら転送先のアドレス)、無い export は `None` @test(sake::guests dynamic::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 転送先の入口を作った後で止まりうる
    ///
    /// 篩型で絞らない: 整数を受け取らず、返す番地はどの値でも (探すだけ)
    #[flux_rs::spec(fn(&mut Self, &Symbol) -> Result<Option<u32>, End>)]
    pub(super) fn find_image_export(&mut self, symbol: &Symbol) -> Result<Option<u32>, End> {
        let found = match symbol {
            Symbol::Name(text) => self.core.image_exports.by_name(text),
            Symbol::Ordinal(ordinal) => self.core.image_exports.by_ordinal(u32::from(*ordinal)),
        };
        match found.cloned() {
            None => Ok(None),
            Some(Export::Code(rva)) => Ok(Some(self.core.image_base.wrapping_add(rva))),
            Some(Export::Forward(target)) => self.forward(&target).map(Some),
        }
    }

    /// 転送 (`MODULE.Name` か `MODULE.#序数`) の先のアドレス。
    #[flux_rs::spec(fn(&mut Self, &str) -> Result<u32, End>)]
    fn forward(&mut self, target: &str) -> Result<u32, End> {
        let (module, rest) = target.rsplit_once('.').ok_or(state("転送の形"))?;
        let symbol = match rest.strip_prefix('#').map(str::parse::<u16>) {
            Some(Ok(ordinal)) => Symbol::Ordinal(ordinal),
            Some(Err(_)) | None => Symbol::Name(rest.to_owned()),
        };
        if self.beside_exe(module) {
            if !self.core.modules.iter().any(|loaded| loaded.name == file_name(module)) {
                return Err(End::Unsupported(Unsupported::Forward(target.to_owned())));
            }
            return self.export(module, &symbol);
        }
        if let Some(addr) = self.guest_entry(module, &symbol)? {
            return Ok(addr);
        }
        let import = Import { module: module.into(), symbol, slot: 0 };
        self.host_gate(&import).ok_or(End::Unsupported(Unsupported::TooManyImports))
    }

    /// `reason` で知らせる関数と引数 (関数、イメージの基底、三つ目の引数)。DLL の初期化の関数を
    /// 初期化の順に (スレッドの初めは置いた順に、終わるときは初期化の逆の順に) 並べ、実行ファイルの TLS の関数はどちらでも DLL の後に
    /// 並べる (Windows 実機の順)。
    #[flux_rs::spec(fn(&Self, &mut Env, TlsReason) -> Result<Vec<(u32, u32, u32)>, End>)]
    pub fn notices(&self, env: &mut Env<'_>, reason: TlsReason) -> Result<Vec<(u32, u32, u32)>, End> {
        // 静的に読み込んだ DLL の初めと、プロセスの終わりでは、三つ目の引数は NULL でない。
        let reserved = match reason {
            TlsReason::ProcessAttach | TlsReason::ProcessDetach => 1,
            TlsReason::ThreadAttach | TlsReason::ThreadDetach => 0,
        };
        let thread = matches!(reason, TlsReason::ThreadAttach | TlsReason::ThreadDetach);
        let mut dlls: Vec<(u32, u32, u32)> = Vec::new();
        for loaded in &self.core.modules {
            if let Some(entry) = loaded.entry
                && (!thread || loaded.thread_calls)
            {
                dlls.push((entry, loaded.base, reserved));
            }
        }
        if reason == TlsReason::ThreadAttach {
            dlls.sort_by_key(|(_, base, _)| self.core.modules.iter().find(|loaded| loaded.base == *base).map(|loaded| loaded.placed));
        }
        let tls: Vec<(u32, u32, u32)> = match self.exe_tls() {
            Some(dir) => self.tls_callbacks(env, dir)?.into_iter().map(|callback| (callback, self.core.image_base, 0)).collect(),
            None => Vec::new(),
        };
        Ok(match reason {
            TlsReason::ProcessAttach | TlsReason::ThreadAttach => dlls.into_iter().chain(tls).collect(),
            TlsReason::ProcessDetach | TlsReason::ThreadDetach => dlls.into_iter().rev().chain(tls).collect(),
        })
    }

    /// 実行ファイルの TLS のディレクトリ。x64 の実行ファイルの分は、32 ビットのスレッドが写さないように x64 の側が持つ。
    ///
    /// # 契約
    /// - 後: 動いている実行ファイルの TLS のディレクトリ @test(sake::guests tls::the_default_host_matches_windows) @test(sake::guests x64tls::the_default_host_matches_windows)
    pub(in crate::win) fn exe_tls(&self) -> Option<crate::pe::Tls> {
        self.core.tls.or(self.win64.tls)
    }

    /// 知らせる関数の `index` 番目が DLL の初期化の関数なら、その DLL の名前。
    pub(super) fn notice_module(&self, entry: u32) -> Option<&str> {
        self.core.modules.iter().find(|loaded| loaded.entry == Some(entry)).map(|loaded| loaded.name.as_str())
    }
}

/// `roots` から `edges` (番号ごとの、続く番号) を幅優先に辿った順。
///
/// # 契約
/// - 後: 着く番号を一度ずつ、着いた順に並べる (`edges` の外の番号は続かない) @test(breadth_first_visits_each_level_in_order)
///
/// 篩型で絞らない: 番号は並びの中の位置で、外のものは辿らない
pub(super) fn breadth_first(roots: &[usize], edges: &[Vec<usize>]) -> Vec<usize> {
    let mut order: Vec<usize> = Vec::new();
    let mut open: std::collections::VecDeque<usize> = roots.iter().copied().collect();
    while let Some(at) = open.pop_front() {
        if !order.contains(&at) {
            order.push(at);
            if let Some(targets) = edges.get(at) {
                for target in targets {
                    open.push_back(*target);
                }
            }
        }
    }
    order
}

impl crate::win::Core {
    /// 置いたゲスト PE だけを探す。互換層の API の入口やメモリ上の疑似 DLL はイメージではない。
    ///
    /// # 契約
    /// - 拒む: 置いたゲスト PE の外なら None
    /// - 後: 実行ファイルを先に、読み込んだ DLL をその順に調べ、最初に `at` を含む基底・RVA・例外ハンドラの印を返す。無ければ `None` @test(sake::guests sehunhandled::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[must_use]
    pub fn guest_image_at(&self, at: u32) -> Option<(u32, u32, &crate::pe::Handlers)> {
        let exe = core::iter::once((self.image_base, self.image_size, &self.image_handlers));
        let dlls = self.modules.iter().map(|module| (module.base, module.size, &module.handlers));
        containing_image(at, exe.chain(dlls))
    }
}

#[cfg(test)]
mod tests {
    use super::{containing_image, LISTED_EXTENSIONS, SYSTEM_DLLS, SYSTEM_MODULES};

    /// 808 で測った一覧 (PowerShell が名前を改行でつないだ ASCII の SHA-256 と数) をそのまま持ち、バイト順で一つずつ並ぶ。
    #[test]
    fn breadth_first_visits_each_level_in_order() {
        // 0 が 1 と 2 を、1 が 3 を import する: 3 は 2 の後。
        let edges = [vec![1, 2], vec![3], vec![], vec![0, 9]];
        assert_eq!(super::breadth_first(&[0], &edges), vec![0, 1, 2, 3, 9]);
        assert_eq!(super::breadth_first(&[2, 2, 1], &edges), vec![2, 1, 3, 0, 9]);
        assert_eq!(super::breadth_first(&[], &edges), Vec::<usize>::new());
    }

    #[test]
    fn system_dlls_are_the_measured_sorted_names() {
        let names: Vec<&str> = SYSTEM_DLLS.lines().collect();
        assert_eq!(names.len(), 2364);
        assert!(names.windows(2).all(|pair| pair[0] < pair[1]), "バイト順で重ならない");
        assert!(names.iter().all(|name| name.as_bytes().ends_with(b".dll") && !name.bytes().any(|byte| byte.is_ascii_uppercase())));
        for (name, absent) in [("riched32.dll", false), ("riched20.dll", false), ("msftedit.dll", false), ("kernel32.dll", false), ("sake_no_such_library.dll", true), ("riched32", true)] {
            assert_eq!(crate::win::Windows::absent_dll(name).is_some(), absent, "{name}");
            assert_eq!(crate::win::Windows::present_dll(name), !absent, "{name}");
        }
    }

    /// .dll でないシステムのファイルの一覧も測ったまま。ksproxy.ax を「無い」と答えず、一覧の無い拡張子も「無い」と答えない。
    #[test]
    fn system_modules_cover_the_measured_extensions() {
        let names: Vec<&str> = SYSTEM_MODULES.lines().collect();
        assert_eq!(names.len(), 53);
        assert!(names.windows(2).all(|pair| pair[0] < pair[1]), "バイト順で重ならない");
        for name in &names {
            let extension = name.rsplit_once('.').map(|(_, extension)| extension);
            assert!(extension.is_some_and(|extension| extension != "dll" && LISTED_EXTENSIONS.contains(&extension)), "{name}");
            assert!(crate::win::Windows::absent_dll(name).is_none(), "{name}");
        }
        for extension in LISTED_EXTENSIONS {
            assert!(crate::win::Windows::absent_dll(&format!("sake_no_such_library.{extension}")).is_some(), "{extension}");
        }
        for extension in ["exe", "xyz"] {
            assert!(crate::win::Windows::absent_dll(&format!("sake_no_such_library.{extension}")).is_none(), "{extension}");
            assert!(!crate::win::Windows::present_dll(&format!("sake_no_such_library.{extension}")), "{extension}");
        }
    }

    /// 探す名前は小文字で拡張子つき。もうその形の名前は写さない。
    #[test]
    fn a_search_name_is_borrowed_when_already_in_shape() {
        for (written, name) in [("KERNEL32.dll", "kernel32.dll"), ("User32", "user32.dll"), ("gdi32", "gdi32.dll"), ("Winspool.DRV", "winspool.drv"), ("sake.dll", "sake.dll")] {
            let found = super::file_name(written);
            assert_eq!(found, name);
            assert_eq!(matches!(found, super::Cow::Borrowed(_)), written == name, "{written}");
        }
    }

    #[test]
    fn first_guest_image_contains_only_its_mapped_span() {
        let images = [
            (0x1000, 0x100, "exe"),
            (0x1100, 0, "empty"),
            (0x1200, 0x80, "dll"),
            (0x1240, 0x80, "second"),
            (0xffff_fff0, 0x10, "top"),
        ];
        for (at, expected) in [
            (0, None),
            (0x0fff, None),
            (0x1000, Some((0x1000, 0, "exe"))),
            (0x10ff, Some((0x1000, 0xff, "exe"))),
            (0x1100, None),
            (0x11ff, None),
            (0x1200, Some((0x1200, 0, "dll"))),
            (0x1240, Some((0x1200, 0x40, "dll"))),
            (0x127f, Some((0x1200, 0x7f, "dll"))),
            (0x1280, Some((0x1240, 0x40, "second"))),
            (0x12c0, None),
            (0xffff_ffef, None),
            (u32::MAX, Some((0xffff_fff0, 0xf, "top"))),
        ] {
            assert_eq!(containing_image(at, images), expected, "{at:#x}");
        }
    }
}
