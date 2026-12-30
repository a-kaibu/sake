//! Windows に在る DLL の表と、読んだ物の形。

use super::*;

/// KnownDLLs (32 ビットのプロセス): 実行ファイルと同じ所に同じ名前の DLL があっても、OS のものを使う。
pub(super) const KNOWN_DLLS: [&str; 34] = [
    "advapi32.dll", "clbcatq.dll", "combase.dll", "comdlg32.dll", "coml2.dll", "difxapi.dll", "gdi32.dll", "gdi32full.dll",
    "gdiplus.dll", "imagehlp.dll", "imm32.dll", "kernel32.dll", "kernelbase.dll", "msctf.dll", "msvcp_win.dll", "msvcrt.dll",
    "normaliz.dll", "nsi.dll", "ntdll.dll", "ole32.dll", "oleaut32.dll", "psapi.dll", "rpcrt4.dll", "sechost.dll",
    "setupapi.dll", "shcore.dll", "shell32.dll", "shlwapi.dll", "ucrtbase.dll", "user32.dll", "win32u.dll", "wldap32.dll",
    "ws2_32.dll", "wow64.dll",
];

/// Windows 実機 (808、Windows 11 26300) で 32 ビットのプロセスが名前だけで探す C:\Windows\SysWOW64 と C:\Windows に
/// ある DLL のファイルの名前 (小文字、一行に一つ、バイト順、2364 個)。docs/measured/kernel32.md の「実在する DLL の一覧」。
pub(super) const SYSTEM_DLLS: &str = include_str!("../system_dlls.txt");

/// 同じ所にある、拡張子が .dll でない読み込めるファイル ([`LISTED_EXTENSIONS`] の .dll の他) の名前 (小文字、一行に一つ、
/// バイト順、53 個)。docs/measured/kernel32.md の「実在する DLL の一覧」。
pub(super) const SYSTEM_MODULES: &str = include_str!("../system_modules.txt");

/// 一覧 ([`SYSTEM_DLLS`] と [`SYSTEM_MODULES`]) を測った拡張子。他の拡張子の名前は、無いことを一覧から言えない。
pub(super) const LISTED_EXTENSIONS: [&str; 8] = ["dll", "ax", "acm", "cpl", "drv", "ocx", "tsp", "ime"];

/// 名前の DLL が Windows 実機のシステムのディレクトリに無いことの証。[`Windows::absent_dll`] だけが作り、
/// LoadLibrary の ERROR_MOD_NOT_FOUND はこれを受け取る関数だけが返す (実在する DLL を「無い」と答えない)。
#[derive(Debug)]
pub struct AbsentDll(pub(super) ());

/// 読み込んだ DLL。
#[derive(Debug, Save)]
pub struct Module {
    /// ファイルの名前 (小文字、拡張子つき)。
    pub name: String,
    /// ゲストから見えるパス (大文字と小文字は元のまま)。
    pub path: String,
    /// 置いた基底。
    pub base: u32,
    /// イメージの大きさ (バイト)。
    pub(in crate::win) size: u32,
    /// 初期化の関数のアドレス。無ければ `None`。
    pub(in crate::win) entry: Option<u32>,
    /// export。
    pub(super) exports: Exports,
    /// 資源のディレクトリがある。
    pub(in crate::win) resources: crate::win::resources::ModuleResources,
    /// 例外のハンドラとして呼んでよい関数 (SafeSEH)。
    pub(in crate::win) handlers: crate::pe::Handlers,
    /// スレッドの初めと終わり (DLL_THREAD_ATTACH・DLL_THREAD_DETACH) を初期化の関数に知らせる
    /// (`DisableThreadLibraryCalls` で知らせなくなる)。
    pub thread_calls: bool,
    /// 置いた順の番号 (1 から。0 はまだつけていない。スレッドの初めの知らせは、初期化の順でなくこの順)。
    pub(super) placed: u32,
    /// 起動のときに読み込んだか、C のランタイム ([`table_runtime`] を除く) か、COM が使っていて、プロセスの終わりまで放さない。
    pub pinned: bool,
    /// 実行中に読み込んだ数から `FreeLibrary` で放した数を引いた数。
    pub loads: u32,
    /// import するゲストの DLL の名前。
    pub(in crate::win) needs: Vec<String>,
    /// 実行中の読み込みで新しく読み込んだものとした表の DLL の名前 (外すときに数を戻す)。
    pub(super) tables: Vec<String>,
    /// x64 のコードの DLL (初期化の関数も x64 で呼ぶ)。
    pub wide: bool,
}

/// 実行中に読んだゲストの DLL: ゲストから見えるパスと中身。
#[derive(Debug, Save)]
pub struct Plug {
    /// ゲストから見えるパス (大文字と小文字は元のまま)。
    pub(in crate::win) path: String,
    /// ファイルの中身。
    pub(in crate::win) bytes: std::rc::Rc<[u8]>,
}

impl Module {
    /// export の表。
    pub(in crate::win) const fn exports(&self) -> &Exports {
        &self.exports
    }
}

/// 読み込める DLL の中身 (名前は小文字、拡張子つき)。
pub(in crate::win) type Libraries = BTreeMap<String, Library>;

/// 読み込める DLL 一つ: ゲストから見えるパス (GetModuleFileNameA) と中身。
#[derive(Debug, Save)]
pub(in crate::win) struct Library {
    pub(super) path: String,
    pub(super) bytes: Contents,
}

/// 読み込める DLL の中身。
#[derive(Debug, Save)]
pub(super) enum Contents {
    /// sake の C のランタイム (全プロセスで共有する、実行ファイルに埋め込んだ中身)。
    Runtime(Embedded),
    /// 実行ファイルの横の DLL (呼び出し元が読んだ中身を写さずに分け持つ)。
    Beside(std::rc::Rc<[u8]>),
}

/// ビルドに埋め込んだ中身。置いたイメージと食い違わないように、書いたビルドの中身のまま保存する。
#[derive(Debug)]
pub(super) enum Embedded {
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
}

impl Contents {
    /// 中身のバイト列。
    ///
    /// # 契約
    /// - 後: 中身のバイト列 (写さない) @test(sake::dll dll::the_default_host_matches_windows)
    pub(super) fn bytes(&self) -> &[u8] {
        match self {
            Contents::Runtime(Embedded::Built(bytes)) => bytes,
            Contents::Runtime(Embedded::Loaded(bytes)) | Contents::Beside(bytes) => bytes,
        }
    }
}

/// sake の C のランタイムを置いたことにする所 (Windows の 32 ビットのシステムの DLL と同じ)。
pub(super) const SYSTEM_DIR: &str = "C:\\Windows\\System32\\";

/// 名前で探して見つけた DLL のパスの、システムのディレクトリの綴り。
pub(super) const SEARCHED_DIR: &str = "C:\\Windows\\SYSTEM32\\";

/// WebBrowser の部品 (CLSID Shell.Explorer) を持つ Windows の DLL の名前。
pub(super) const WEB_BROWSER_DLL: &str = "ieframe.dll";

/// Windows が覚えている kernelbase.dll のパス (大文字の綴り、guest/loadexw.golden の start.kernelbase.dll)。
pub(in crate::win) const KERNELBASE_PATH: &str = r"C:\Windows\System32\KERNELBASE.dll";
