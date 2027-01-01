//! DLL の読み込み: 実行ファイルと同じ所の DLL ([`crate::run::Library`]) を、import の名前で探して
//! 置き、import を export へ結び、初期化の関数 (DllMain) を呼ぶ順を持つ。
//!
//! 探す順は Windows と同じく、KnownDLLs に載る DLL はいつも OS のもの (sake では互換層の関数の
//! 表)、それ以外は実行ファイルと同じ所が先で、無ければ OS のもの。読み込みは依存の先から順に
//! 終え、その順 (初期化の順) に DLL_PROCESS_ATTACH を知らせる。DLL_THREAD_ATTACH はファイルを置いた順
//! (import を幅優先で辿った順) に知らせる。終わるときは初期化の逆の順に知らせる。実行ファイルの TLS の関数は、初めも終わりも DLL の後 (Windows 実機の順)。

use sake_kernel32_core::memory::regions::{At, Region};
use sake_num::{Absent, OrAbsent as _};
use sake_save::{Input, LoadError, Save, Writer};
use std::borrow::Cow;

use super::*;
use crate::pe::{Export, Exports};
mod known;
use known::{KNOWN_DLLS, SYSTEM_DLLS, SYSTEM_MODULES, LISTED_EXTENSIONS, Contents, Embedded, SYSTEM_DIR, SEARCHED_DIR, WEB_BROWSER_DLL};
pub use known::{AbsentDll, Module, Plug};
pub(super) use known::{Libraries, Library};
pub(in crate::win) use known::KERNELBASE_PATH;
mod load;
mod exports;
mod plugs;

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
#[must_use]
pub fn table_runtime(name: &str) -> bool {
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
pub(super) const DLL_SUFFIX: &str = ".dll";

/// import に書かれたモジュールの名前を、探すときの名前 (小文字、拡張子が無ければ `.dll`) にする。
///
/// # 契約
/// - 後: 小文字にし、拡張子が無ければ `.dll` を足した名前。もうその形なら `module` を借りる (文字列を確保しない) @test(a_search_name_is_borrowed_when_already_in_shape)
pub(super) fn file_name(module: &str) -> Cow<'_, str> {
    let dotted = module.contains('.');
    if dotted && !module.bytes().any(|byte| byte.is_ascii_uppercase()) {
        return Cow::Borrowed(module);
    }
    let suffix = if dotted { "" } else { DLL_SUFFIX };
    let mut name = [module, suffix].concat();
    name.make_ascii_lowercase();
    name.into()
}

/// アドレス `at` を含む最初のイメージの基底・RVA・記録。範囲は [基底, 基底 + 大きさ)。
///
/// # 契約
/// - 拒む: どの範囲にも入らなければ None
/// - 後: 含む最初のイメージの基底・RVA・記録。無ければ `None`。範囲はアドレス 0 へ折り返さない @test(first_guest_image_contains_only_its_mapped_span)
fn containing_image<T, I: IntoIterator<Item = (u32, u32, T)>>(at: u32, images: I) -> Option<(u32, u32, T)> {
    images.into_iter().find_map(|(base, size, record)| {
        let rva = (at >= base).then(|| At { base: at, offset: base }.back())?;
        (rva < size).then_some((base, rva, record))
    })
}

impl Windows {
    /// WebBrowser の部品 (guest/crt/sakeweb.c) を作る関数の番地。読み込んでいなければ、Windows の部品の DLL の名前とパスで読み込む。
    ///
    /// # 契約
    /// - 拒む: DLL を置けなければ `End`
    /// - 後: 部品の DLL を読み込んだ状態にして、その CreateWebBrowser の番地 @test(sake::guests webhost::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &mut Env) -> Result<u32, End>)]
    pub fn web_browser_maker(&mut self, env: &mut Env<'_>) -> Result<u32, End> {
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
}

/// `roots` から `edges` (番号ごとの、続く番号) を幅優先に辿った順。
///
/// # 契約
/// - 後: 着く番号を一度ずつ、着いた順に並べる (`edges` の外の番号は続かない) @test(breadth_first_visits_each_level_in_order)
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
