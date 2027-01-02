//! 読んだ物の形。

use super::*;

/// 読み込んだ DLL。
pub type Module = sake_winload::modules::Module<Image>;

/// 読み込んだ DLL の像の、export・資源・例外のハンドラ。
#[derive(Debug, Save)]
pub struct Image {
    /// イメージの大きさ (バイト)。
    pub(in crate::win) size: u32,
    /// export。
    pub(in crate::win) exports: Exports,
    /// 資源のディレクトリがある。
    pub(in crate::win) resources: crate::win::resources::ModuleResources,
    /// 例外のハンドラとして呼んでよい関数 (SafeSEH)。
    pub(in crate::win) handlers: crate::pe::Handlers,
}

/// 実行中に読んだゲストの DLL: ゲストから見えるパスと中身。
#[derive(Debug, Save)]
pub struct Plug {
    /// ゲストから見えるパス (大文字と小文字は元のまま)。
    pub(in crate::win) path: String,
    /// ファイルの中身。
    pub(in crate::win) bytes: std::rc::Rc<[u8]>,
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
