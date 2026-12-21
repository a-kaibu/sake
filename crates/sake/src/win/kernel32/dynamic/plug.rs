//! 実行中のゲストの DLL の読み込みと解放 (kernel32 の `LoadLibraryA`・`LoadLibraryExA`・`LoadLibraryExW`・`FreeLibrary`)。
//!
//! 読み込みは三つの段を順に進む ([`Phase`])。
//! 1. ファイルを読む: 名前の DLL と、それが import する読み込んでいない DLL を、探す所 ([`Search`]) の順に記憶域で探し、一つずつ
//!    全体を読む。読んでいる間、呼んだスレッドは止まる ([`crate::win::Whole::Library`])。どれかが無いかイメージでなければ、何も置かずに断る。
//! 2. 全て読めたら、依存の先から順に置いて import を結び ([`crate::win::Windows::place_plugs`])、その順に DllMain を
//!    DLL_PROCESS_ATTACH (三つ目の引数は NULL) で呼ぶ。
//! 3. 呼び終えたら基底を返す。DllMain が FALSE を返したら、終わりの知らせをして外し、断る。
//!
//! `FreeLibrary` は読み込んだ数を減らし、どの読み込みからも import を辿って着かなくなった DLL ([`unreached`]) に、放した DLL から import を
//! 深さ優先に辿る順 ([`detach_order`]) で DLL_PROCESS_DETACH を知らせてから外す。
//!
//! Windows のローダは一つの錠の中で動く。他のスレッドが DllMain の途中の読み込み・解放は、錠が空くまで待つ ([`super::lock`])。

use std::collections::BTreeMap;

use kome::{IoId, IoOutcome, ThreadId};

use crate::end::{End, Unsupported};
use crate::host::HostPath;
use crate::pe::PeError;
use crate::svc::files::FileKey;
use crate::text::Wtf8;
use crate::win::api::{TRUE, unsupported};
use crate::win::callback::{Arg, Callback, Then};
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::file::{Started, Unstarted, read_whole, whole_bytes};
use crate::win::kernel32::folders::{Chars, Named, read_path_in};
use crate::win::kernel32::library::{module_stem, served, with_extension};
use crate::win::kernel32::needs;
use crate::win::kernel32::path::{PathError, resolve};
use crate::win::modules::{Plug, breadth_first, runtime};
use crate::win::{Answered, Pending, Reply, TlsReason, Whole, Windows, state};

/// 依存の DLL を探す所。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Search {
    /// 実行ファイルのディレクトリから (旗 0)。
    Standard,
    /// 実行ファイルのディレクトリの代わりに、読み込む DLL のディレクトリから (LOAD_WITH_ALTERED_SEARCH_PATH と完全な名前)。
    Altered(HostPath),
}

/// 読み込みか解放の途中。
#[derive(Debug)]
pub(in crate::win) struct Work {
    /// 呼ばれた関数の名前 (止めるときに使う)。
    api: &'static str,
    /// 今の段。
    phase: Phase,
}

/// 読み込みと解放の段。
#[derive(Debug)]
enum Phase {
    /// ファイルを読んでいる。
    Fetch(Fetch),
    /// 置いた DLL の DllMain を DLL_PROCESS_ATTACH で呼んでいる。
    Attach {
        /// 読み込んだ DLL の名前。
        root: String,
        /// 置いた DLL の名前 (初期化の順)。
        placed: Vec<String>,
        /// 次に知らせる DLL の番号。
        next: usize,
    },
    /// 外す DLL の DllMain を DLL_PROCESS_DETACH で呼んでいる。
    Detach {
        /// 外す DLL の名前 (知らせる順)。
        dying: Vec<String>,
        /// 次に知らせる DLL の番号。
        next: usize,
        /// 外し終えたときの答え。
        done: Done,
    },
}

/// 外し終えたときの答え: 戻り値と、変えるなら最後のエラー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Done {
    value: u32,
    error: Option<WinError>,
}

/// ファイルを読む段の状態。
#[derive(Debug)]
struct Fetch {
    /// 読み込む DLL の名前 (小文字、拡張子つき)。
    root: String,
    /// 依存を探す所。
    search: Search,
    /// 読んだ DLL (名前から)。
    found: BTreeMap<String, Plug>,
    /// まだ探していない依存の名前。
    needs: Vec<String>,
    /// 読んでいる DLL の名前と道筋。
    reading: Option<(String, HostPath)>,
    /// 読んだファイルを断る理由 (読み終えたときに決まる)。
    refused: Option<WinError>,
}

/// スレッドごとの途中の読み込みと解放 (DllMain の中の呼び出しが内側で最後)。
#[derive(Debug, Default)]
pub(in crate::win) struct Loader {
    /// ローダの錠。
    pub(super) lock: super::lock::Lock,
    works: BTreeMap<ThreadId, Vec<Work>>,
}

impl Loader {
    /// 終わったスレッド `thread` の途中の仕事を忘れる。
    ///
    /// # 契約
    /// - 後: `thread` の途中の仕事は無い
    /// - 変える: self
    /// - 失敗: 何も変えない
    pub(in crate::win) fn forget(&mut self, thread: ThreadId) {
        self.works.remove(&thread);
    }

    /// `thread` の一番内側の仕事。
    ///
    /// # 契約
    /// - 拒む: 無ければ内部の不変条件の違反
    /// - 後: `thread` の最後に積んだ仕事
    fn top(&mut self, thread: ThreadId) -> Result<&mut Work, End> {
        self.works.get_mut(&thread).and_then(|works| works.last_mut()).ok_or(state("途中の読み込みが無い"))
    }

    /// `thread` の一番内側の仕事を外す。
    ///
    /// # 契約
    /// - 拒む: 無ければ内部の不変条件の違反
    /// - 後: `thread` の最後に積んだ仕事を外して返す (無くなればスレッドの欄も消す)
    /// - 変える: self
    /// - 失敗: 何も変えない
    fn pop(&mut self, thread: ThreadId) -> Result<Work, End> {
        let works = self.works.get_mut(&thread).ok_or(state("途中の読み込みが無い"))?;
        let work = works.pop().ok_or(state("途中の読み込みが無い"))?;
        if works.is_empty() {
            self.works.remove(&thread);
        }
        Ok(work)
    }
}

/// 道筋 `path` の、ゲストから見える名前 (`C:\` から)。
///
/// # 契約
/// - 拒む: ASCII でない部分があれば `None` (GetModuleFileNameA の変換と合わせて測っていない)
/// - 後: 部分を `\` でつないだ完全な名前 @test(sake::guests loadplug::the_default_host_matches_windows)
fn shown(path: &HostPath) -> Option<String> {
    let parts: Option<Vec<&str>> = path.parts().iter().map(|part| part.as_str().filter(|text| text.is_ascii())).collect();
    parts.map(|parts| format!("C:\\{}", parts.join("\\")))
}

/// 道筋 `path` のディレクトリと最後の部分。
///
/// # 契約
/// - 拒む: 根か、最後の部分が ASCII でなければ `None`
/// - 後: 最後の部分を除いた道筋と、拡張子を補った ([`with_extension`]) 最後の部分
fn split_file(path: &HostPath) -> Option<(HostPath, String)> {
    let (last, parents) = path.parts().split_last()?;
    let file = last.as_str().filter(|text| text.is_ascii())?;
    Some((HostPath::new(parents.to_vec()), with_extension(file)))
}

/// ディレクトリ `dir` のファイル `file` の道筋。
///
/// # 契約
/// - 後: `dir` の部分の後に `file` を足した道筋
fn inside(dir: &HostPath, file: &str) -> HostPath {
    let mut parts = dir.parts().to_vec();
    parts.push(Wtf8::from(file));
    HostPath::new(parts)
}

/// 今読み込んでいる DLL のうち、どの根からも import を辿って着かないもの。`edges` は DLL ごとに、根か (実行ファイルが import したか、
/// 読み込んだ数が 0 でない) と、import する DLL の番号。
///
/// # 契約
/// - 後: 根から `edges` を辿って着くものを除いた番号 (小さい順) @test(only_modules_reached_from_a_root_stay)
///
/// 篩型で絞らない: 番号は並びの中の位置で、外のものは辿らない
#[flux_rs::spec(fn(&[(bool, Vec<usize>)]) -> Vec<usize>)]
pub(super) fn unreached(edges: &[(bool, Vec<usize>)]) -> Vec<usize> {
    let roots: Vec<usize> = edges.iter().enumerate().filter(|(_, (root, _))| *root).map(|(index, _)| index).collect();
    let targets: Vec<Vec<usize>> = edges.iter().map(|(_, targets)| targets.clone()).collect();
    let reached = breadth_first(&roots, &targets);
    (0..edges.len()).filter(|index| !reached.contains(index)).collect()
}

/// `first` を放したときに終わりの知らせを送る順。`edges` は [`unreached`] と同じ。
///
/// `first` から import を並びの順に深さ優先で辿り、import する DLL が全て順に入ったものを入れる (guest/loadplug.golden の four.free:
/// plugwide、plugtop、plugbase、plugside)。
///
/// # 契約
/// - 拒む: `first` が根か `first` を import する DLL があるか、着かなくなる DLL が互いに import し合うなら `None` (その順は測っていない)
/// - 後: [`unreached`] の番号を一度ずつ、import する DLL が import される DLL より先に並ぶ順 @test(modules_leave_depth_first_after_their_importers)
///
/// 篩型で絞らない: 番号は並びの中の位置で、外のものは辿らない
#[flux_rs::spec(fn(&[(bool, Vec<usize>)], usize) -> Option<Vec<usize>>)]
pub(super) fn detach_order(edges: &[(bool, Vec<usize>)], first: usize) -> Option<Vec<usize>> {
    let mut order: Vec<usize> = Vec::new();
    let mut open = vec![first];
    while let Some(at) = open.pop() {
        let held = edges.iter().enumerate().any(|(index, (_, targets))| targets.contains(&at) && !order.contains(&index));
        if held || order.contains(&at) || edges.get(at).is_none_or(|(root, _)| *root) {
            continue;
        }
        order.push(at);
        open.extend(edges.get(at).into_iter().flat_map(|(_, targets)| targets.iter().rev()).copied());
    }
    (order.len() == unreached(edges).len()).then_some(order)
}

/// 読み込んだ DLL の [`unreached`] と [`detach_order`] の見る形。
///
/// # 契約
/// - 後: 並びの順に、根か (起動のときからあるか、読み込んだ数が 0 でない) と、import する読み込んだ DLL の番号
fn edges(modules: &[crate::win::modules::Module]) -> Vec<(bool, Vec<usize>)> {
    let index = |name: &String| modules.iter().position(|other| other.name == *name);
    modules.iter().map(|loaded| (loaded.pinned || loaded.loads != 0, loaded.needs.iter().filter_map(index).collect())).collect()
}

/// 読み込んだ数を減らした DLL `first` を放したときに、終わりの知らせを送る DLL の名前 (送る順)。
///
/// # 契約
/// - 拒む: 並びに無ければ内部の不変条件の違反、着かなくなる DLL が互いに import し合うなら `Unsupported`
/// - 後: まだ着くなら空。他は [`detach_order`] の順
fn dying(modules: &[crate::win::modules::Module], api: &'static str, first: usize) -> Result<Vec<String>, End> {
    let edges = edges(modules);
    if !unreached(&edges).contains(&first) {
        return Ok(Vec::new());
    }
    let order = detach_order(&edges, first).ok_or(unsupported(api, Kernel32Case::ImportCycle))?;
    Ok(order.into_iter().filter_map(|index| modules.get(index)).map(|loaded| loaded.name.clone()).collect())
}

/// パスを含む名前 `name` (`chars` の文字) のゲストの DLL を読み込む。`altered` は LOAD_WITH_ALTERED_SEARCH_PATH。
///
/// # 契約
/// - 拒む: [`read_path_in`] の拒む名前、ASCII でないファイルの名前、他のスレッドの DllMain の途中、同じ名前で別のファイルの DLL が読み込んで
///   あるとき、[`advance`] の拒むものなら `End`
/// - 後: 同じファイルを読み込んであれば数を一つ増やしてその基底 (最後のエラーは変えない)。なければ読み込みを始め、[`advance`] の答え @test(sake::guests loadplug::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読み込みの途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, Chars, bool) -> Result<Reply, End>)]
pub(super) fn load_path(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: u32, chars: Chars, altered: bool) -> Result<Reply, End> {
    let path = match read_path_in(ctx, api, name, chars)? {
        Named::Path(path) => path,
        Named::Fail(error) => return ctx.fail(error, 0),
        Named::Raise(reply) => return Ok(reply),
    };
    let (dir, file) = split_file(&path).ok_or(unsupported(api, Kernel32Case::NonAsciiName))?;
    let path = inside(&dir, &file);
    let full = shown(&path).ok_or(unsupported(api, Kernel32Case::NonAsciiName))?;
    let wanted = file.to_ascii_lowercase();
    if let Some(loaded) = ctx.core().modules.iter().find(|loaded| loaded.name == wanted) {
        if !loaded.path.eq_ignore_ascii_case(&full) {
            return Err(unsupported(api, Kernel32Case::SameNameOtherFile));
        }
        return again(ctx, api, &wanted);
    }
    let search = if altered { Search::Altered(dir) } else { Search::Standard };
    begin(ctx, api, wanted, search, Some(path))
}

/// 読み込んだゲストの DLL `wanted` の数を一つ増やし、その基底を返す。
///
/// # 契約
/// - 拒む: 読み込んでいなければ内部の不変条件の違反、数があふれるか他のスレッドの DllMain の途中なら `Unsupported`
/// - 後: 数を一つ増やして基底 (最後のエラーは変えない) @test(sake::guests loadplug::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, &str) -> Result<Reply, End>)]
pub(super) fn again(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, wanted: &str) -> Result<Reply, End> {
    if let Some(reply) = needs::loader_enter(ctx)? {
        return Ok(reply);
    }
    let module = ctx.parts().1.modules.iter_mut().find(|loaded| loaded.name == wanted).ok_or(state("読み込んだ DLL が無い"))?;
    module.loads = module.loads.checked_add(1).ok_or(unsupported(api, Kernel32Case::LoadCountOverflow))?;
    let base = module.base;
    needs::loader_leave(ctx)?;
    Ok(Reply::Return(base))
}

/// 名前 `wanted` (小文字、拡張子つき) のゲストの DLL の読み込みを始める。`path` は決まった道筋 (無ければ探す)。
///
/// # 契約
/// - 拒む: 他のスレッドの DllMain の途中か [`advance`] の拒むものなら `End`
/// - 後: [`advance`] の答え
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読み込みの途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, String, Search, Option<HostPath>) -> Result<Reply, End>)]
pub(super) fn begin(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, wanted: String, search: Search, path: Option<HostPath>) -> Result<Reply, End> {
    let thread = ctx.thread();
    if let Some(reply) = needs::loader_enter(ctx)? {
        return Ok(reply);
    }
    let needs = if path.is_some() { Vec::new() } else { vec![wanted.clone()] };
    let fetch = Fetch { root: wanted.clone(), search, found: BTreeMap::new(), needs, reading: None, refused: None };
    ctx.dll_mut().loader.works.entry(thread).or_default().push(Work { api, phase: Phase::Fetch(fetch) });
    if let Some(path) = path
        && let Some(reply) = open(ctx, api, &wanted, &path)?
    {
        return Ok(reply);
    }
    advance(ctx)
}

/// 道筋 `path` の DLL `name` を読むために開き、読み込みを出す。
///
/// # 契約
/// - 拒む: 開けない・共有できない・4 GiB を超える・要求を作れないファイル (測っていない) は `Unsupported`
/// - 後: 在れば読み込みを出してスレッドを止める答え。空のファイルは断る理由を覚えて `None`。無ければ `None`
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 開いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, &str, &HostPath) -> Result<Option<Reply>, End>)]
fn open(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: &str, path: &HostPath) -> Result<Option<Reply>, End> {
    let thread = ctx.thread();
    match read_whole(ctx, path)? {
        Ok(Started::Reading(io, file)) => {
            fetching(ctx, thread)?.reading = Some((name.to_owned(), path.clone()));
            Ok(Some(Reply::Block(Pending::Whole { io, file, reader: Whole::Library, answer: None })))
        }
        Ok(Started::Empty) => {
            fetching(ctx, thread)?.refused = Some(WinError::BAD_EXE_FORMAT);
            Ok(None)
        }
        Ok(Started::Missing) | Err(Unstarted::NoDirectory) => Ok(None),
        Err(Unstarted::Unopenable | Unstarted::Shared | Unstarted::TooLarge | Unstarted::NoResources) => Err(unsupported(api, Kernel32Case::UnopenableLibrary)),
    }
}

/// スレッドの一番内側の、ファイルを読む段。
///
/// # 契約
/// - 拒む: ファイルを読む段でなければ内部の不変条件の違反
/// - 後: その段の状態
fn fetching<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>, thread: ThreadId) -> Result<&'a mut Fetch, End> {
    match &mut ctx.dll_mut().loader.top(thread)?.phase {
        Phase::Fetch(fetch) => Ok(fetch),
        Phase::Attach { .. } | Phase::Detach { .. } => Err(state("ファイルを読む段でない読み込み")),
    }
}

/// DLL のファイルを読み終えた。中身を調べて、import する DLL をまだ探していないものに足す。
///
/// # 契約
/// - 拒む: 読んでいない要求、失敗か取消の終端、読む途中で変わったファイル、扱わない形のイメージは `End`
/// - 後: イメージなら読んだものとして覚え、イメージでなければ断る理由 (ERROR_BAD_EXE_FORMAT) を覚える。ファイルを閉じる。答えは
///   待ちが解けた後の [`resumed`] が決める @test(sake::guests loadplug::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読んだものを覚えた後で止まる
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, IoId, FileKey, IoOutcome, &[u8]) -> Result<Answered, End>)]
pub(in crate::win) fn settled(ctx: &mut Ctx<'_, '_, Kernel32>, _io: IoId, file: FileKey, outcome: IoOutcome, data: &[u8]) -> Result<Answered, End> {
    let thread = ctx.thread();
    let api = ctx.dll_mut().loader.top(thread)?.api;
    let expected = ctx.core().files.length(file).ok_or(state("読んでいる DLL が表に無い"))?;
    let bytes = whole_bytes(outcome, expected, data)?.ok_or(unsupported(api, Kernel32Case::UnopenableLibrary))?;
    let fetch = fetching(ctx, thread)?;
    let (name, path) = fetch.reading.take().ok_or(state("読んでいない DLL の読み込みが終端した"))?;
    match crate::pe::parse_dll(bytes) {
        Ok(image) => {
            let shown = shown(&path).ok_or(unsupported(api, Kernel32Case::NonAsciiName))?;
            for import in &image.imports {
                let needed = crate::win::modules::file_name(&import.module);
                if needed != name && !fetch.needs.contains(&needed) && !fetch.found.contains_key(&needed) {
                    fetch.needs.push(needed);
                }
            }
            fetch.found.insert(name, Plug { path: shown, bytes: bytes.into() });
        }
        Err(PeError::Unsupported(feature)) => return Err(End::Unsupported(Unsupported::Image(feature))),
        Err(PeError::Truncated(_) | PeError::Malformed(_)) => fetch.refused = Some(WinError::BAD_EXE_FORMAT),
    }
    let (_, core, env) = ctx.parts();
    core.files.end(file, expected, false, env.host);
    core.files.close(file, env.host);
    Ok(Answered { value: 0, error: WinError::SUCCESS })
}

/// 探す所の決まらない依存 `name` の置き場。
enum Place {
    /// 探さなくてよい (読み込んだ DLL、OS の DLL、sake の C のランタイム、実行ファイルと同じ所の DLL)。
    Known,
    /// 記憶域のこの道筋を順に試す。
    Try(Vec<HostPath>),
}

/// 依存 `name` を `search` の順で探す所。
///
/// # 契約
/// - 拒む: `PATH` のディレクトリの名前を扱えなければ `Unsupported`
/// - 後: 読み込んだ DLL・KnownDLLs・C のランタイムは探さない。他は、`search` のディレクトリ、OS のディレクトリ、現在のディレクトリ、`PATH` の順。
///   OS にある DLL は OS のディレクトリの番でそれになる @test(sake::guests loadplug::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, &str, &Search) -> Result<Place, End>)]
fn place(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: &str, search: &Search) -> Result<Place, End> {
    if ctx.core().modules.iter().any(|loaded| loaded.name == name) || Windows::known_dll(name) || runtime(name).is_some() {
        return Ok(Place::Known);
    }
    let root = HostPath::new(Vec::new());
    let first = match search {
        Search::Standard => {
            if needs::beside_exe(ctx, name) {
                return Ok(Place::Known);
            }
            &root
        }
        Search::Altered(dir) => dir,
    };
    let mut tries = vec![inside(first, name)];
    if Windows::absent_dll(name).is_none() || served(module_stem(name)) {
        // OS のディレクトリより先の所にあればそれ、無ければ OS のもの。
        return Ok(Place::Try(tries));
    }
    for dir in [&["Windows", "system32"][..], &["Windows", "System"], &["Windows"]] {
        tries.push(inside(&HostPath::new(dir.iter().map(|part| Wtf8::from(*part)).collect()), name));
    }
    tries.push(inside(&ctx.dll().current_dir, name));
    let code_page = ctx.core().code_page;
    for dir in ctx.dll().environment.value(b"PATH").unwrap_or_default().split(|byte| *byte == b';').filter(|dir| !dir.is_empty()) {
        match resolve(dir, code_page, &root) {
            Ok(dir) => tries.push(inside(&dir, name)),
            Err(PathError::Guest(_)) => {}
            Err(PathError::Unsupported(case)) => return Err(unsupported(api, case)),
        }
    }
    Ok(Place::Try(tries))
}

/// ファイルを読む段を進める: まだ探していない依存を一つずつ探し、在れば読み込みを出す。全て揃えば置いて知らせ始める。
///
/// # 契約
/// - 拒む: [`place`]・[`open`]・[`crate::win::Windows::place_plugs`] の拒むものなら `End`
/// - 後: 読むファイルがあればスレッドを止める答え。無い DLL があれば NULL と ERROR_MOD_NOT_FOUND、イメージでないファイルは NULL と
///   ERROR_BAD_EXE_FORMAT。揃えば置いて [`attach`] の答え @test(sake::guests loadplug::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 置く途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>) -> Result<Reply, End>)]
fn advance(ctx: &mut Ctx<'_, '_, Kernel32>) -> Result<Reply, End> {
    let thread = ctx.thread();
    let api = ctx.dll_mut().loader.top(thread)?.api;
    loop {
        let fetch = fetching(ctx, thread)?;
        if let Some(error) = fetch.refused {
            ctx.dll_mut().loader.pop(thread)?;
            needs::loader_leave(ctx)?;
            return ctx.fail(error, 0);
        }
        let Some(name) = fetch.needs.pop() else { break };
        let search = fetch.search.clone();
        let Place::Try(tries) = place(ctx, api, &name, &search)? else { continue };
        for path in &tries {
            if let Some(reply) = open(ctx, api, &name, path)? {
                return Ok(reply);
            }
            if fetching(ctx, thread)?.refused.is_some() {
                break;
            }
        }
        let in_system = Windows::absent_dll(&name).is_none() || served(module_stem(&name));
        let fetch = fetching(ctx, thread)?;
        if fetch.refused.is_none() && (!in_system || name == fetch.root) {
            fetch.refused = Some(WinError::MOD_NOT_FOUND);
        }
    }
    let fetch = fetching(ctx, thread)?;
    let root = fetch.root.clone();
    if !fetch.found.contains_key(&root) && !needs::beside_exe(ctx, &root) {
        ctx.dll_mut().loader.pop(thread)?;
        needs::loader_leave(ctx)?;
        return ctx.fail(WinError::MOD_NOT_FOUND, 0);
    }
    let fetch = fetching(ctx, thread)?;
    let found = core::mem::take(&mut fetch.found);
    let altered = matches!(fetch.search, Search::Altered(_));
    let placed = needs::place_plugs(ctx, &root, found, altered)?;
    ctx.dll_mut().loader.top(thread)?.phase = Phase::Attach { root, placed, next: 0 };
    attach(ctx)
}

/// ファイルの読み込みの待ちが解けた。
///
/// # 契約
/// - 拒む: [`advance`] の拒むもの
/// - 後: [`advance`] の答え
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`advance`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Kernel32>) -> Result<Reply, End>)]
pub(in crate::win) fn resumed(ctx: &mut Ctx<'_, '_, Kernel32>) -> Result<Reply, End> {
    advance(ctx)
}

/// `names` の `next` 番目から後で、初期化の関数を持つ最初の DLL の番号・関数・基底。
///
/// # 契約
/// - 拒む: 無ければ `None`
/// - 後: 読み込んである DLL の中で、上のとおり
#[flux_rs::spec(fn(&Ctx<Kernel32>, &[String], usize) -> Option<(usize, u32, u32)>)]
fn next_entry(ctx: &Ctx<'_, '_, Kernel32>, names: &[String], next: usize) -> Option<(usize, u32, u32)> {
    names.iter().enumerate().skip(next).find_map(|(index, name)| {
        let module = ctx.core().modules.iter().find(|loaded| loaded.name == *name)?;
        Some((index, module.entry?, module.base))
    })
}

/// 初期化の関数 `entry` を `reason` で呼ぶ答え (実行中の読み込みと解放は、三つ目の引数が NULL)。
///
/// # 契約
/// - 後: 基底・理由・NULL を渡して呼び、戻れば [`returned`] へ続く
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(u32, u32, TlsReason) -> Reply)]
fn call(entry: u32, base: u32, reason: TlsReason) -> Reply {
    Reply::Call(Callback { target: entry, args: vec![Arg::Value(base), Arg::Value(reason.value()), Arg::Value(0)], then: Then::Library })
}

/// 置いた DLL に初めの知らせを順に送る。送り終えたら基底を返す。
///
/// # 契約
/// - 拒む: 知らせる段でないか、読み込んだ DLL が無ければ内部の不変条件の違反
/// - 後: 次の DLL の DllMain を呼ぶ答え。無ければ仕事を外して基底 @test(sake::guests loadplug::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 仕事を外した後で止まる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>) -> Result<Reply, End>)]
fn attach(ctx: &mut Ctx<'_, '_, Kernel32>) -> Result<Reply, End> {
    let thread = ctx.thread();
    let Phase::Attach { root, placed, next } = &ctx.dll_mut().loader.top(thread)?.phase else { return Err(state("知らせる段でない読み込み")) };
    let (root, placed, next) = (root.clone(), placed.clone(), *next);
    if let Some((index, entry, base)) = next_entry(ctx, &placed, next) {
        ctx.dll_mut().loader.top(thread)?.phase = Phase::Attach { root, placed, next: index.saturating_add(1) };
        return Ok(call(entry, base, TlsReason::ProcessAttach));
    }
    ctx.dll_mut().loader.pop(thread)?;
    needs::loader_leave(ctx)?;
    let base = ctx.core().modules.iter().find(|loaded| loaded.name == root).ok_or(state("読み込んだ DLL が無い"))?.base;
    Ok(Reply::Return(base))
}

/// 外す DLL に終わりの知らせを順に送る。送り終えたら外して答える。
///
/// # 契約
/// - 拒む: 外す段でなければ内部の不変条件の違反。外せなければ `End`
/// - 後: 次の DLL の DllMain を呼ぶ答え。無ければ DLL を全て外し、仕事を外して決めた答え @test(sake::guests loadplug::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 外す途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>) -> Result<Reply, End>)]
fn detach(ctx: &mut Ctx<'_, '_, Kernel32>) -> Result<Reply, End> {
    let thread = ctx.thread();
    let Phase::Detach { dying, next, done } = &ctx.dll_mut().loader.top(thread)?.phase else { return Err(state("外す段でない解放")) };
    let (dying, next, done) = (dying.clone(), *next, *done);
    if let Some((index, entry, base)) = next_entry(ctx, &dying, next) {
        ctx.dll_mut().loader.top(thread)?.phase = Phase::Detach { dying, next: index.saturating_add(1), done };
        return Ok(call(entry, base, TlsReason::ProcessDetach));
    }
    for name in &dying {
        needs::remove_plug(ctx, name)?;
    }
    ctx.dll_mut().loader.pop(thread)?;
    needs::loader_leave(ctx)?;
    if let Some(error) = done.error {
        ctx.set_last_error(error)?;
    }
    Ok(Reply::Return(done.value))
}

/// DllMain が `result` を返した。
///
/// # 契約
/// - 拒む: DllMain を呼ぶ段でなければ内部の不変条件の違反。[`attach`]・[`detach`] の拒むもの
/// - 後: 初めの知らせに FALSE を返したら、読み込みで増やした数を戻し、着かなくなった DLL のうち知らせたものに [`detach_order`] の順に終わりを知らせ、全て外して NULL と ERROR_DLL_INIT_FAILED。他は次の知らせ @test(sake::guests loadplug::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 知らせる途中で止まる
///
/// 篩型で絞らない: 語はどの値でも (0 かどうかだけを見る)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32) -> Result<Reply, End>)]
pub(in crate::win) fn returned(ctx: &mut Ctx<'_, '_, Kernel32>, result: u32) -> Result<Reply, End> {
    let thread = ctx.thread();
    let work = ctx.dll_mut().loader.top(thread)?;
    let api = work.api;
    match &work.phase {
        Phase::Detach { .. } => detach(ctx),
        Phase::Attach { root, placed, next } if result == 0 => {
            let root = root.clone();
            let told: Vec<String> = placed.iter().take(*next).cloned().collect();
            let modules = &mut ctx.parts().1.modules;
            let first = modules.iter().position(|loaded| loaded.name == root).ok_or(state("読み込んだ DLL が無い"))?;
            if let Some(module) = modules.get_mut(first) {
                module.loads = module.loads.saturating_sub(1);
            }
            let (dying, unseen): (Vec<String>, Vec<String>) = dying(modules, api, first)?.into_iter().partition(|name| told.contains(name));
            ctx.dll_mut().loader.top(thread)?.phase = Phase::Detach { dying, next: 0, done: Done { value: 0, error: Some(WinError::DLL_INIT_FAILED) } };
            for name in &unseen {
                needs::remove_plug(ctx, name)?;
            }
            detach(ctx)
        }
        Phase::Attach { .. } => attach(ctx),
        Phase::Fetch(_) => Err(state("ファイルを読む段の DllMain の戻り")),
    }
}

/// 基底 `base` の読み込んだゲストの DLL を一つ放す。
///
/// # 契約
/// - 拒む: 他のスレッドの DllMain の途中なら `Unsupported`。[`detach`] の拒むもの
/// - 後: 起動のときに読み込んだ DLL は何もせず TRUE。他は数を一つ減らし、着かなくなった DLL を [`detach_order`] の順に外して TRUE @test(sake::guests loadplug::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 数を減らした後で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32) -> Result<Reply, End>)]
pub(super) fn free(ctx: &mut Ctx<'_, '_, Kernel32>, base: u32) -> Result<Reply, End> {
    const API: &str = "FreeLibrary";
    let thread = ctx.thread();
    if let Some(reply) = needs::loader_enter(ctx)? {
        return Ok(reply);
    }
    let modules = &mut ctx.parts().1.modules;
    let module = modules.iter_mut().find(|loaded| loaded.base == base).ok_or(state("読み込んだ DLL が無い"))?;
    if module.pinned || module.loads == 0 {
        needs::loader_leave(ctx)?;
        return Ok(Reply::Return(TRUE));
    }
    module.loads = module.loads.saturating_sub(1);
    let first = modules.iter().position(|loaded| loaded.base == base).ok_or(state("読み込んだ DLL が無い"))?;
    let dying = dying(modules, API, first)?;
    if dying.is_empty() {
        needs::loader_leave(ctx)?;
        return Ok(Reply::Return(TRUE));
    }
    let phase = Phase::Detach { dying, next: 0, done: Done { value: TRUE, error: None } };
    ctx.dll_mut().loader.works.entry(thread).or_default().push(Work { api: API, phase });
    detach(ctx)
}

#[cfg(test)]
mod tests {
    use super::{detach_order, unreached};

    #[test]
    fn only_modules_reached_from_a_root_stay() {
        assert_eq!(unreached(&[]), Vec::<usize>::new());
        // 0 は根、1 は 0 の依存、2 と 3 は互いに import するが根から着かない。
        let edges = [(true, vec![1]), (false, vec![]), (false, vec![3]), (false, vec![2, 1])];
        assert_eq!(unreached(&edges), vec![2, 3]);
        // 根が無ければ全て。
        assert_eq!(unreached(&[(false, vec![1]), (false, vec![0])]), vec![0, 1]);
        // 並びの外の番号は辿らない。
        assert_eq!(unreached(&[(true, vec![7])]), Vec::<usize>::new());
    }

    #[test]
    fn modules_leave_depth_first_after_their_importers() {
        // guest/loadplug.c の four: 0 plugbase、1 plugtop (0)、2 plugside、3 plugwide (1, 2)。
        let four = [(false, vec![]), (false, vec![0]), (false, vec![]), (false, vec![1, 2])];
        assert_eq!(detach_order(&four, 3), Some(vec![3, 1, 0, 2]));
        // 0 が 1 と 2 を、1 が 2 を import する: 2 は、import する 0 と 1 の後に一度だけ。
        assert_eq!(detach_order(&[(false, vec![2, 1]), (false, vec![2]), (false, vec![])], 0), Some(vec![0, 1, 2]));
        // 根が import する DLL は残る。
        assert_eq!(detach_order(&[(true, vec![2]), (false, vec![2]), (false, vec![])], 1), Some(vec![1]));
        // 互いに import し合う DLL。
        assert_eq!(detach_order(&[(false, vec![1]), (false, vec![0])], 0), None);
        assert_eq!(detach_order(&[(false, vec![1]), (false, vec![2]), (false, vec![1])], 0), None);
        assert_eq!(detach_order(&[], 0), Some(Vec::new()));
    }
}
