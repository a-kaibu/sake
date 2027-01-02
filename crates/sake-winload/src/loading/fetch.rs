//! 読み込む DLL と、それが import する読み込んでいない DLL のファイルを、探す所の順に読む。

use std::rc::Rc;

use sake_host::HostPath;
use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::files::names::NamePage;
use sake_kernel32_core::ledger::names::{file_name, module_stem};
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_pe::{PeError, parse_dll};
use sake_save::Save;
use sake_text::Wtf8;
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt, Step};
use sake_winapi::word::Word;
use sake_winfiles::path::{PathError, resolve};
use sake_winfiles::whole::{ReadWhole, Unread, Writers};

use super::{Errand, Loading, Next, Placing, Turn, leave, refused, state};
use crate::known::{absent, known};
use crate::spelling::{inside, shown};

/// 実行中に読んだゲストの DLL: ゲストから見えるパスと中身。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Plug {
    /// ゲストから見えるパス (大文字と小文字は元のまま)。
    pub path: String,
    /// ファイルの中身。
    pub bytes: Rc<[u8]>,
}

/// 読んだ DLL (名前から)。
pub type Found = BTreeMap<String, Plug>;

/// 依存の DLL を探す所。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) enum Search {
    /// 実行ファイルのディレクトリから (旗 0)。
    Standard,
    /// 実行ファイルのディレクトリの代わりに、読み込む DLL のディレクトリから (LOAD_WITH_ALTERED_SEARCH_PATH と完全な名前)。
    Altered(HostPath),
    /// LOAD_LIBRARY_SEARCH_* の旗の指す所だけから。現在のディレクトリと `PATH` は探さない。
    Flagged {
        /// 読み込む DLL のディレクトリ (LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR)。
        dll_dir: Option<HostPath>,
        /// 実行ファイルのディレクトリ (LOAD_LIBRARY_SEARCH_APPLICATION_DIR・LOAD_LIBRARY_SEARCH_DEFAULT_DIRS)。
        exe_dir: bool,
    },
    /// ALTERED と LOAD_LIBRARY_SEARCH_* の組み合わせ。依存を探すことになれば失敗する。
    Conflicting,
}

impl Search {
    /// 実行ファイルと同じ所の DLL を使わないか。
    const fn hides_exe_dir(&self) -> bool {
        matches!(self, Search::Altered(_) | Search::Flagged { exe_dir: false, .. } | Search::Conflicting)
    }
}

/// ファイルを読む段の状態。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Fetch {
    /// 読み込む DLL の名前 (小文字、拡張子つき)。
    root: String,
    /// 依存を探す所。
    search: Search,
    /// 読んだ DLL。
    found: Found,
    /// まだ探していない依存の名前。
    needs: Vec<String>,
    /// 読み込み終えたときの最後のエラー (`None` なら変えない)。
    left: Option<WinError>,
}

/// 読んでいるファイル。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Reading {
    /// 読む段の状態。
    fetch: Fetch,
    /// 読んでいる DLL の名前。
    name: String,
    /// 読んでいる道筋。
    path: HostPath,
    /// 無ければ次に試す道筋 (後ろから)。
    later: Vec<HostPath>,
}

/// 名前だけの `root` (小文字、拡張子つき) を探し始める。読み込み終えたときの最後のエラーは `left`。
pub(super) fn named(root: String, left: Option<WinError>) -> Fetch {
    Fetch { needs: vec![root.clone()], root, search: Search::Standard, found: Found::new(), left }
}

/// 決まった道筋 `path` の `root` を読み始める。依存は `search` の所から探す。
pub(super) fn at_path(root: String, path: HostPath, search: Search) -> Reading {
    Reading { name: root.clone(), fetch: Fetch { root, search, found: Found::new(), needs: Vec::new(), left: None }, path, later: Vec::new() }
}

/// ファイルを読む頼み。
pub(super) fn open(reading: Reading) -> Step<Errand, Next> {
    Step::Ask(Errand::Read(ReadWhole { path: reading.path.clone(), writers: Writers::Allowed }), Next::Reading(reading))
}

/// 何も置かずに、錠を出て断る。
fn given_up(loads: &mut dyn Loading, error: WinError) -> Turn {
    leave(loads, Answer::fail(error, 0))
}

/// まだ探していない依存を一つずつ探す。全て揃えば置く。
pub(super) fn advance(loads: &mut dyn Loading, mut fetch: Fetch) -> Turn {
    while let Some(name) = fetch.needs.pop() {
        if let Some(tries) = tries(loads, &name, &fetch.search)? {
            // 重ねた旗は、OS にない依存を探す段で断る (Windows 実機 guest/loadsearch.golden の combined flags)。
            if fetch.search == Search::Conflicting && !in_system(loads, &name) {
                return given_up(loads, WinError::INVALID_PARAMETER);
            }
            return look(loads, (fetch, name), tries);
        }
    }
    if !fetch.found.contains_key(&fetch.root) && !loads.beside_exe(&fetch.root) {
        return given_up(loads, WinError::MOD_NOT_FOUND);
    }
    Ok(placing(fetch))
}

/// 読んだ DLL を置く頼み。
fn placing(Fetch { root, search, found, left, .. }: Fetch) -> Step<Errand, Next> {
    Step::Ask(Errand::Place(Placing { root: root.clone(), found, altered: search.hides_exe_dir() }), Next::Placed(root, left))
}

/// 依存 `name` を道筋 `later` の後ろから順に読む。どこにも無ければ、OS の DLL は読まずに済み、他は ERROR_MOD_NOT_FOUND で断る。
fn look(loads: &mut dyn Loading, (fetch, name): (Fetch, String), mut later: Vec<HostPath>) -> Turn {
    if let Some(path) = later.pop() {
        return Ok(open(Reading { fetch, name, path, later }));
    }
    // 読み込む DLL そのものが無いことは、全て探した後で決める。
    if name == fetch.root || in_system(loads, &name) {
        return advance(loads, fetch);
    }
    given_up(loads, WinError::MOD_NOT_FOUND)
}

/// OS のディレクトリにある DLL か。
fn in_system(loads: &dyn Loading, name: &str) -> bool {
    absent(name).is_none() || loads.served(module_stem(name))
}

/// 依存 `name` を探す道筋 (後ろから順に試す)。読み込んだ DLL・KnownDLLs・C のランタイム・実行ファイルと同じ所の DLL は探さない (`None`)。
/// 他は、`search` のディレクトリ、OS のディレクトリ、現在のディレクトリ、`PATH` の順。OS にある DLL は OS のディレクトリの番で
/// それになる。[`Search::Flagged`] は、指す所の後は OS のディレクトリだけ。
fn tries(loads: &dyn Loading, name: &str, search: &Search) -> Result<Option<Vec<HostPath>>, Halt> {
    if loads.placed(name).is_some() || known(name) || loads.runtime(name) || (*search == Search::Standard && loads.beside_exe(name)) {
        return Ok(None);
    }
    let root = HostPath::new(Vec::new());
    let firsts = match search {
        Search::Standard => [Some(&root), None],
        Search::Altered(dir) => [Some(dir), None],
        Search::Flagged { dll_dir, exe_dir } => [dll_dir.as_ref(), exe_dir.then_some(&root)],
        Search::Conflicting => [None, None],
    };
    let mut tries: Vec<HostPath> = firsts.into_iter().flatten().map(|dir| inside(dir, name)).collect();
    if in_system(loads, name) {
        tries.reverse();
        return Ok(Some(tries));
    }
    for dir in [&["Windows", "system32"][..], &["Windows", "System"], &["Windows"]] {
        tries.push(inside(&HostPath::new(dir.iter().map(|part| Wtf8::from(*part)).collect()), name));
    }
    if matches!(search, Search::Flagged { .. }) {
        tries.reverse();
        return Ok(Some(tries));
    }
    tries.push(inside(loads.current_dir(), name));
    let page = NamePage::ansi(loads.code_page());
    let listed = loads.environment().value(b"PATH", loads.code_page()).map_err(state)?.absent_default(Absent::Unset);
    for dir in listed.split(|byte| *byte == b';') {
        if dir.is_empty() {
            continue;
        }
        match resolve(dir, page, &root) {
            Ok(dir) => tries.push(inside(&dir, name)),
            Err(PathError::Guest(_)) => {}
            Err(PathError::Unsupported(case)) => return Err(refused(case)),
        }
    }
    tries.reverse();
    Ok(Some(tries))
}

/// ファイルを読み終えた。無ければ次の道筋、イメージでなければ ERROR_BAD_EXE_FORMAT で断る。
pub(super) fn arrived(loads: &mut dyn Loading, reading: Reading, read: Result<Vec<u8>, Unread>) -> Turn {
    match read {
        Ok(bytes) => image(loads, reading, bytes.into()),
        Err(Unread::Missing | Unread::NoDirectory) => look(loads, (reading.fetch, reading.name), reading.later),
        Err(Unread::Empty) => given_up(loads, WinError::BAD_EXE_FORMAT),
        Err(Unread::Unopenable | Unread::Shared | Unread::TooLarge | Unread::NoResources | Unread::Changed) => Err(refused(Kernel32Case::UnopenableLibrary)),
    }
}

/// 読んだ中身 `bytes` を覚え、import する DLL をまだ探していないものに足す。
fn image(loads: &mut dyn Loading, Reading { mut fetch, name, path, .. }: Reading, bytes: Rc<[u8]>) -> Turn {
    let imports = match loads.word() {
        Word::Narrow => parse_dll::<u32>(&bytes).map(|image| image.imports),
        Word::Wide => parse_dll::<u64>(&bytes).map(|image| image.imports),
    };
    let path = || shown(&path).ok_or(refused(Kernel32Case::NonAsciiName));
    match imports {
        Ok(imports) => {
            for import in &imports {
                let needed = file_name(&import.module).into_owned();
                if needed != name && !fetch.needs.contains(&needed) && !fetch.found.contains_key(&needed) {
                    fetch.needs.push(needed);
                }
            }
            fetch.found.insert(name, Plug { path: path()?, bytes });
            advance(loads, fetch)
        }
        // 扱わない形の像は、置く側がその訳で止まる。
        Err(PeError::Unsupported(_)) => {
            fetch.found.insert(name.clone(), Plug { path: path()?, bytes });
            Ok(placing(Fetch { root: name, ..fetch }))
        }
        Err(PeError::Truncated(_) | PeError::Malformed(_)) => given_up(loads, WinError::BAD_EXE_FORMAT),
    }
}
