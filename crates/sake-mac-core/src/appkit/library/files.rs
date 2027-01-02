//! 開くパネルと保存のパネル、`NSURL`、道を返す関数と配列のメソッドの表。

use super::{Assembly, Method, Methods, Sending, methods};

/// `assembly` にメソッドの呼び口を置いた表。
pub(super) struct Tables {
    /// `NSSavePanel`
    pub(super) save: Methods,
    /// `NSSavePanel` のクラスメソッド。
    pub(super) save_class: Methods,
    /// `NSOpenPanel` が足すメソッド。
    pub(super) open: Methods,
    /// `NSOpenPanel` のクラスメソッド。
    pub(super) open_class: Methods,
    /// `NSURL`
    pub(super) url: Methods,
    /// `NSURL` のクラスメソッド。
    pub(super) url_class: Methods,
    /// `NSSearchPathForDirectoriesInDomains` の番地。
    pub(super) search: u64,
}

/// 表を作る。
pub(super) fn tables(assembly: &mut Assembly) -> Tables {
    // C の関数の 3 番目の引数は RDX、2 番目は RSI、1 番目は RDI で、syscall が壊すものは無い
    let search = assembly.ask(Method::Files(FileMethod::SearchPaths));
    let run = assembly.looping(Method::Files(FileMethod::RunModal), Sending::Modal);
    let mut ask = |method: FileMethod| assembly.ask(Method::Files(method));
    let save = methods([
        (b"setCanCreateDirectories:", ask(FileMethod::SetCanCreate)),
        (b"canCreateDirectories", ask(FileMethod::CanCreate)),
        (b"setAllowedFileTypes:", ask(FileMethod::SetTypes)),
        (b"setDirectoryURL:", ask(FileMethod::SetDirectory)),
        (b"setNameFieldStringValue:", ask(FileMethod::SetName)),
        (b"nameFieldStringValue", ask(FileMethod::Name)),
        (b"URL", ask(FileMethod::Url)),
        (b"runModal", run),
    ]);
    let open = methods([
        (b"setCanChooseFiles:", ask(FileMethod::SetFiles)),
        (b"setCanChooseDirectories:", ask(FileMethod::SetDirectories)),
        (b"setAllowsMultipleSelection:", ask(FileMethod::SetMultiple)),
        (b"canChooseFiles", ask(FileMethod::Files)),
        (b"canChooseDirectories", ask(FileMethod::Directories)),
        (b"allowsMultipleSelection", ask(FileMethod::Multiple)),
        (b"URLs", ask(FileMethod::Urls)),
    ]);
    let save_class = methods([(b"savePanel", ask(FileMethod::SavePanel))]);
    let open_class = methods([(b"openPanel", ask(FileMethod::OpenPanel))]);
    let url = methods([(b"path", ask(FileMethod::Path))]);
    let url_class = methods([(b"fileURLWithPath:", ask(FileMethod::FileUrl))]);
    Tables { save, save_class, open, open_class, url, url_class, search }
}

/// パネルと道のメソッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileMethod {
    /// `+[NSSavePanel savePanel]`
    SavePanel,
    /// `+[NSOpenPanel openPanel]`
    OpenPanel,
    /// `-setCanCreateDirectories:`
    SetCanCreate,
    /// `-canCreateDirectories`
    CanCreate,
    /// `-setAllowedFileTypes:`
    SetTypes,
    /// `-setDirectoryURL:`
    SetDirectory,
    /// `-setNameFieldStringValue:`
    SetName,
    /// `-nameFieldStringValue`
    Name,
    /// `-URL`
    Url,
    /// `-runModal` の始め。
    RunModal,
    /// `-setCanChooseFiles:`
    SetFiles,
    /// `-setCanChooseDirectories:`
    SetDirectories,
    /// `-setAllowsMultipleSelection:`
    SetMultiple,
    /// `-canChooseFiles`
    Files,
    /// `-canChooseDirectories`
    Directories,
    /// `-allowsMultipleSelection`
    Multiple,
    /// `-URLs`
    Urls,
    /// `-[NSURL path]`
    Path,
    /// `+[NSURL fileURLWithPath:]`
    FileUrl,
    /// `NSSearchPathForDirectoriesInDomains`
    SearchPaths,
}
