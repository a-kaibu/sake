//! 実行中のゲストの DLL の読み込みと解放 (kernel32 の `LoadLibraryA`・`LoadLibraryExA`・`LoadLibraryExW`・`FreeLibrary`)。
//!
//! 読み込みは三つの段を順に進む ([`Phase`])。
//! 1. ファイルを読む: 名前の DLL と、それが import する読み込んでいない DLL を、探す所 ([`Search`]) の順に記憶域で探し、一つずつ
//!    全体を読む。読んでいる間、呼んだスレッドは止まる ([`crate::win::Whole::Library`])。どれかが無いかイメージでなければ、何も置かずに断る。
//! 2. 全て読めたら、依存の先から順に置いて import を結び ([`crate::win::Windows::place_plugs`])、その順に DllMain を
//!    DLL_PROCESS_ATTACH (三つ目の引数は NULL) で呼ぶ。
//! 3. 呼び終えたら基底を返す。DllMain が FALSE を返したら、終わりの知らせをして外し、断る。
//!
//! `FreeLibrary` は読み込んだ数を減らし、どの読み込みからも import を辿って着かなくなった DLL に、放した DLL から import を
//! 深さ優先に辿る順 ([`super::leave`]) で DLL_PROCESS_DETACH を知らせてから外す。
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
use crate::win::kernel32::file::{Started, Unstarted, Writers, read_whole, whole_bytes};
use crate::win::kernel32::folders::{Chars, Named, read_path_in};
use crate::win::kernel32::library::{Counting, module_stem, served, with_extension};
use crate::win::kernel32::needs;
use crate::win::kernel32::names::NamePage;
use crate::win::kernel32::path::{PathError, resolve};
use crate::win::modules::{Plug, runtime, table_runtime};
use super::leave::{Leaving, leaving};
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
        dying: Leaving,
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
    /// - 変える: self
    /// - 失敗: 何も変えない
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

/// パスを含む名前 `name` (`chars` の文字) のゲストの DLL を読み込む。`altered` は LOAD_WITH_ALTERED_SEARCH_PATH。
///
/// # 契約
/// - 拒む: [`read_path_in`] の拒む名前、ASCII でないファイルの名前、同じ名前で別のファイルの DLL が読み込んで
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

/// GetModuleHandleExW が見つけた後の、ゲストの DLL の (読み込んだ数, 放しても外れないか)。
///
/// # 契約
/// - 拒む: 数があふれれば `None`
/// - 後: [`Counting::Added`] は外れない DLL の他の数を一つ増やし、[`Counting::Pinned`] は外れない印を付け、[`Counting::Unchanged`] は何も変えない @kani(plug_counts)
///
/// 篩型で絞らない: 数はどの値でも (あふれは断る)
#[flux_rs::spec(fn(u32, bool, Counting) -> Option<(u32, bool)>)]
pub(super) const fn counted(loads: u32, pinned: bool, counting: Counting) -> Option<(u32, bool)> {
    match (counting, pinned) {
        (Counting::Unchanged, _) | (Counting::Added, true) => Some((loads, pinned)),
        (Counting::Pinned, _) => Some((loads, true)),
        (Counting::Added, false) => match loads.checked_add(1) {
            Some(loads) => Some((loads, false)),
            None => None,
        },
    }
}

/// 見つけたゲストの DLL `base` を GetModuleHandleExW が数える。
///
/// # 契約
/// - 拒む: 読み込んでいなければ内部の不変条件の違反、数があふれれば `Unsupported`
/// - 後: [`counted`] の数と印。数えないなら錠を待たない。錠を待つならスレッドを止める答え
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 錠に入った後で数があふれて止まる
///
/// 篩型で絞らない: 番地はどの値でも (探すだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, Counting) -> Result<Option<Reply>, End>)]
pub(super) fn count(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, base: u32, counting: Counting) -> Result<Option<Reply>, End> {
    if counting == Counting::Unchanged {
        return Ok(None);
    }
    if let Some(reply) = needs::loader_enter(ctx)? {
        return Ok(Some(reply));
    }
    let module = ctx.parts().1.modules.iter_mut().find(|loaded| loaded.base == base).ok_or(state("読み込んだ DLL が無い"))?;
    (module.loads, module.pinned) = counted(module.loads, module.pinned, counting).ok_or(unsupported(api, Kernel32Case::LoadCountOverflow))?;
    needs::loader_leave(ctx)?;
    Ok(None)
}

/// 終わるスレッドが放すゲストの DLL `base` の数を一つ減らす (FreeLibraryAndExitThread)。
///
/// # 契約
/// - 拒む: 外れる DLL が出る手放し (終わりの知らせと、スレッドの終わりの知らせの順を測っていない) は `Unsupported`、読み込んでいなければ内部の不変条件の違反
/// - 後: 外れない DLL と、依存だけで読み込んだ DLL は何も変えず、他は数を一つ減らす。錠を待つならスレッドを止める答え
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 数を減らした後で止まる
///
/// 篩型で絞らない: 番地はどの値でも (探すだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32) -> Result<Option<Reply>, End>)]
pub(super) fn release(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, base: u32) -> Result<Option<Reply>, End> {
    if let Some(reply) = needs::loader_enter(ctx)? {
        return Ok(Some(reply));
    }
    if dropped(ctx, api, base)?.is_some() {
        return Err(unsupported(api, Kernel32Case::GuestDllUnloadedByExit));
    }
    needs::loader_leave(ctx)?;
    Ok(None)
}

/// 読み込んだゲストの DLL `wanted` の数を一つ増やし、その基底を返す。
///
/// # 契約
/// - 拒む: 読み込んでいなければ内部の不変条件の違反、数があふれれば `Unsupported`
/// - 後: 数を一つ増やして基底 (最後のエラーは変えない) @test(sake::guests loadplug::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 錠に入った後で数があふれて止まる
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

/// 名前だけの `wanted` (小文字、拡張子つき) の、実行ファイルと同じ所の DLL かランタイムの読み込みを始める。
///
/// # 契約
/// - 拒む: [`needs::left_by_load`]・[`begin`] の拒むもの
/// - 後: [`begin`] の答え。[`table_runtime`] の DLL は、Windows で一緒に読み込まれる DLL の初期化が残す値を最後のエラーに書く (DllMain を持たないので、すぐに読み終わる) @test(sake::guests loadpairs::the_default_host_matches_windows) @test(sake::guests loadquartz::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読み込みの途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, &str) -> Result<Reply, End>)]
pub(super) fn named(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, wanted: &str) -> Result<Reply, End> {
    let left = if table_runtime(wanted) { needs::left_by_load(ctx, api, module_stem(wanted))? } else { None };
    let reply = begin(ctx, api, wanted.to_owned(), Search::Standard, None)?;
    if let (Some(error), Reply::Return(_)) = (left, &reply) {
        ctx.set_last_error(error)?;
    }
    Ok(reply)
}

/// 名前 `wanted` (小文字、拡張子つき) のゲストの DLL の読み込みを始める。`path` は決まった道筋 (無ければ探す)。
///
/// # 契約
/// - 拒む: [`advance`] の拒むものなら `End`
/// - 後: [`advance`] の答え
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読み込みの途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, String, Search, Option<HostPath>) -> Result<Reply, End>)]
fn begin(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, wanted: String, search: Search, path: Option<HostPath>) -> Result<Reply, End> {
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
    match read_whole(ctx, path, Writers::Allowed)? {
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
/// - 変える: ctx
/// - 失敗: 何も変えない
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
    match crate::pe::parse_dll::<u32>(bytes) {
        Ok(image) => {
            let shown = shown(&path).ok_or(unsupported(api, Kernel32Case::NonAsciiName))?;
            for import in &image.imports {
                let needed = crate::win::modules::file_name(&import.module).into_owned();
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
    core.files.finish_reading(file, expected, env.host);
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
#[flux_rs::spec(fn(&Ctx<Kernel32>, &str, &str, &Search) -> Result<Place, End>)]
fn place(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, name: &str, search: &Search) -> Result<Place, End> {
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
    let page = NamePage::ansi(ctx.core().code_page);
    for dir in ctx.dll().environment.value(b"PATH").unwrap_or_default().split(|byte| *byte == b';') {
        if dir.is_empty() {
            continue;
        }
        match resolve(dir, page, &root) {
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
    if let Some((index, entry, base)) = next_entry(ctx, dying.names(), next) {
        ctx.dll_mut().loader.top(thread)?.phase = Phase::Detach { dying, next: index.saturating_add(1), done };
        return Ok(call(entry, base, TlsReason::ProcessDetach));
    }
    for name in dying.names() {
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
/// - 後: 初めの知らせに FALSE を返したら、読み込みで増やした数を戻し、着かなくなった DLL のうち知らせたものに [`leaving`] の順に終わりを知らせ、全て外して NULL と ERROR_DLL_INIT_FAILED。他は次の知らせ @test(sake::guests loadplug::the_default_host_matches_windows)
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
            let (dying, unseen) = leaving(modules, api, first)?.told(&told);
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

/// 基底 `base` の読み込んだゲストの DLL の数を一つ減らし、着かなくなって外れる DLL を返す。
///
/// # 契約
/// - 拒む: 読み込んでいなければ内部の不変条件の違反、[`leaving`] の拒むもの
/// - 後: 外れない DLL と数が 0 の DLL は変えない。外れる DLL が無ければ `None` @test(sake::guests loadplug::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 数を減らした後で止まる
///
/// 篩型で絞らない: 番地はどの値でも (探すだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32) -> Result<Option<Leaving>, End>)]
fn dropped(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, base: u32) -> Result<Option<Leaving>, End> {
    let modules = &mut ctx.parts().1.modules;
    let first = modules.iter().position(|loaded| loaded.base == base).ok_or(state("読み込んだ DLL が無い"))?;
    let module = modules.get_mut(first).ok_or(state("読み込んだ DLL が無い"))?;
    if module.pinned || module.loads == 0 {
        return Ok(None);
    }
    module.loads = module.loads.saturating_sub(1);
    let dying = leaving(modules, api, first)?;
    Ok((!dying.names().is_empty()).then_some(dying))
}

/// 基底 `base` の読み込んだゲストの DLL を一つ放す。
///
/// # 契約
/// - 拒む: [`dropped`]・[`detach`] の拒むもの
/// - 後: 起動のときに読み込んだ DLL は何もせず TRUE。他は数を一つ減らし、着かなくなった DLL を [`leaving`] の順に外して TRUE。[`table_runtime`] の DLL (quartz.dll) が外れれば最後のエラーは ERROR_CLASS_DOES_NOT_EXIST @test(sake::guests loadplug::the_default_host_matches_windows) @test(sake::guests loadquartz::the_default_host_matches_windows)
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
    let Some(dying) = dropped(ctx, API, base)? else {
        needs::loader_leave(ctx)?;
        return Ok(Reply::Return(TRUE));
    };
    // Windows の quartz.dll は外れるときに登録していないクラスを消そうとする (guest/loadquartz.golden の free)。
    let error = dying.names().iter().any(|name| table_runtime(name)).then_some(WinError::CLASS_DOES_NOT_EXIST);
    let phase = Phase::Detach { dying, next: 0, done: Done { value: TRUE, error } };
    ctx.dll_mut().loader.works.entry(thread).or_default().push(Work { api: API, phase });
    detach(ctx)
}
