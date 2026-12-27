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

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_ordered::BTreeMap;

use kome::{IoId, IoOutcome, ThreadId};

use crate::end::{End, Unsupported};
use crate::host::HostPath;
use crate::pe::PeError;
use crate::svc::files::FileKey;
use crate::text::Wtf8;
use crate::win::api::{Api, unsupported};
use crate::win::callback::{Arg, Callback, Then};
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::file::{Started, Unstarted, Writers, read_whole, whole_bytes};
use crate::win::kernel32::library::{module_stem, served};
use crate::win::kernel32::needs;
use crate::win::kernel32::names::NamePage;
use crate::win::kernel32::path::{PathError, resolve};
use crate::win::modules::{Plug, runtime};
use crate::win::word::Word;
use super::leave::{Leaving, leaving};
use crate::win::{Answered, Pending, Reply, TlsReason, Whole, Windows, state};

/// 依存の DLL を探す所。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Search {
    /// 実行ファイルのディレクトリから (旗 0)。
    #[save(1)]
    Standard,
    /// 実行ファイルのディレクトリの代わりに、読み込む DLL のディレクトリから (LOAD_WITH_ALTERED_SEARCH_PATH と完全な名前)。
    #[save(2)]
    Altered(#[save(1)] HostPath),
}

/// 読み込みか解放の途中。
#[derive(Debug, Save)]
pub struct Work {
    /// 呼ばれた関数の名前 (止めるときに使う)。
    #[save(1)]
    pub api: &'static Api,
    /// 今の段。
    #[save(2)]
    pub phase: Phase,
}

/// 読み込みと解放の段。
#[derive(Debug, Save)]
pub enum Phase {
    /// ファイルを読んでいる。
    #[save(1)]
    Fetch(#[save(1)] Fetch),
    /// 置いた DLL の DllMain を DLL_PROCESS_ATTACH で呼んでいる。
    #[save(2)]
    Attach {
        /// 読み込んだ DLL の名前。
        #[save(1)]
        root: String,
        /// 置いた DLL の名前 (初期化の順)。
        #[save(2)]
        placed: Vec<String>,
        /// 次に知らせる DLL の番号。
        #[save(3)]
        next: usize,
    },
    /// 外す DLL の DllMain を DLL_PROCESS_DETACH で呼んでいる。
    #[save(3)]
    Detach {
        /// 外す DLL の名前 (知らせる順)。
        #[save(1)]
        dying: Leaving,
        /// 次に知らせる DLL の番号。
        #[save(2)]
        next: usize,
        /// 外し終えたときの答え。
        #[save(3)]
        done: Done,
    },
}

/// 外し終えたときの答え: 戻り値と、変えるなら最後のエラー。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Done {
    /// 呼び出し元へ返す値。
    #[save(1)]
    pub value: u32,
    /// 置く最後のエラー (無ければ変えない)。
    #[save(2)]
    pub error: Option<WinError>,
}

/// ファイルを読む段の状態。
#[derive(Debug, Save)]
pub struct Fetch {
    /// 読み込む DLL の名前 (小文字、拡張子つき)。
    #[save(1)]
    pub root: String,
    /// 依存を探す所。
    #[save(2)]
    pub search: Search,
    /// 読んだ DLL (名前から)。
    #[save(3)]
    pub found: BTreeMap<String, Plug>,
    /// まだ探していない依存の名前。
    #[save(4)]
    pub needs: Vec<String>,
    /// 読んでいる DLL の名前と道筋。
    #[save(5)]
    pub reading: Option<(String, HostPath)>,
    /// 読んだファイルを断る理由 (読み終えたときに決まる)。
    #[save(6)]
    pub refused: Option<WinError>,
}

/// スレッドごとの途中の読み込みと解放 (DllMain の中の呼び出しが内側で最後)。
#[derive(Debug, Default, Save)]
pub struct Loader {
    /// ローダの錠。
    #[save(1)]
    pub(super) lock: super::lock::Lock,
    /// スレッドごとの、読み込みの続き (入れ子の内側が後ろ)。
    #[save(2)]
    pub works: BTreeMap<ThreadId, Vec<Work>>,
}

impl Loader {
    /// 終わったスレッド `thread` の途中の仕事を忘れる。
    pub(in crate::win) fn forget(&mut self, thread: ThreadId) {
        self.works.remove(&thread);
    }

    /// `thread` の一番内側の仕事。
    fn top(&mut self, thread: ThreadId) -> Result<&mut Work, End> {
        self.works.get_mut(&thread).and_then(|works| works.last_mut()).ok_or(state("途中の読み込みが無い"))
    }

    /// `thread` の一番内側の仕事を外す。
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
#[must_use]
pub fn shown(path: &HostPath) -> Option<String> {
    let parts: Option<Vec<&str>> = path.parts().iter().map(|part| part.as_str().filter(|text| text.is_ascii())).collect();
    parts.map(|parts| format!("C:\\{}", parts.join("\\")))
}

/// ディレクトリ `dir` のファイル `file` の道筋。
#[must_use]
pub fn inside(dir: &HostPath, file: &str) -> HostPath {
    let mut parts = dir.parts().to_vec();
    parts.push(Wtf8::from(file));
    HostPath::new(parts)
}

/// 道筋 `path` の DLL `name` を読むために開き、読み込みを出す。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, &str, &HostPath) -> Result<Option<Reply>, End>)]
pub fn open(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: &str, path: &HostPath) -> Result<Option<Reply>, End> {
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
    let api = ctx.dll_mut().loader.top(thread)?.api.name;
    let expected = ctx.core().files.length(file).ok_or(state("読んでいる DLL が表に無い"))?;
    let bytes = whole_bytes(outcome, expected, data)?.ok_or(unsupported(api, Kernel32Case::UnopenableLibrary))?;
    let fetch = fetching(ctx, thread)?;
    let (name, path) = fetch.reading.take().ok_or(state("読んでいない DLL の読み込みが終端した"))?;
    let imports = match needs::word(ctx) {
        Word::Narrow => crate::pe::parse_dll::<u32>(bytes).map(|image| image.imports),
        Word::Wide => crate::pe::parse_dll::<u64>(bytes).map(|image| image.imports),
    };
    let fetch = fetching(ctx, thread)?;
    match imports {
        Ok(imports) => {
            let shown = shown(&path).ok_or(unsupported(api, Kernel32Case::NonAsciiName))?;
            for import in &imports {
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
    for dir in ctx.dll().environment.value(b"PATH", ctx.core().code_page)?.absent_default(Absent::Unset).split(|byte| *byte == b';') {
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
pub fn advance(ctx: &mut Ctx<'_, '_, Kernel32>) -> Result<Reply, End> {
    let thread = ctx.thread();
    let api = ctx.dll_mut().loader.top(thread)?.api.name;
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
#[flux_rs::spec(fn(&mut Ctx<Kernel32>) -> Result<Reply, End>)]
pub(in crate::win) fn resumed(ctx: &mut Ctx<'_, '_, Kernel32>) -> Result<Reply, End> {
    advance(ctx)
}

/// `names` の `next` 番目から後で、初期化の関数を持つ最初の DLL の番号・関数・基底。
fn next_entry(ctx: &Ctx<'_, '_, Kernel32>, names: &[String], next: usize) -> Option<(usize, u32, u32)> {
    names.iter().enumerate().skip(next).find_map(|(index, name)| {
        let module = ctx.core().modules.iter().find(|loaded| loaded.name == *name)?;
        Some((index, module.entry?, module.base))
    })
}

/// 初期化の関数 `entry` を `reason` で呼ぶ答え (実行中の読み込みと解放は、三つ目の引数が NULL)。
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
pub fn detach(ctx: &mut Ctx<'_, '_, Kernel32>) -> Result<Reply, End> {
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
            let (dying, unseen) = leaving(modules, api.name, first)?.told(&told);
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

