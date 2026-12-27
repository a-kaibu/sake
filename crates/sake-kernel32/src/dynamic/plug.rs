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

use sake_ordered::BTreeMap;
use sake::end::End;
use sake::host::HostPath;
use sake::win::leaf::called;
use sake::win::api::{TRUE, unsupported};
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::kernel32::{Kernel32, needs};
use crate::folders::{Chars, Named, read_path_in};
use crate::library::Counting;
use sake::win::kernel32::library::{module_stem, with_extension};
use sake::win::modules::table_runtime;
use sake::win::kernel32::dynamic::leave::{Leaving, leaving};
use sake::win::{Reply, state};
use sake::win::kernel32::dynamic::plug::{Done, Fetch, Phase, Search, Work, advance, detach, inside, open, shown};

/// 道筋 `path` のディレクトリと最後の部分。
fn split_file(path: &HostPath) -> Option<(HostPath, String)> {
    let (last, parents) = path.parts().split_last()?;
    let file = last.as_str().filter(|text| text.is_ascii())?;
    Some((HostPath::new(parents.to_vec()), with_extension(file)))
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
    if let Some(loaded) = needs::modules(ctx).iter().find(|loaded| loaded.name == wanted) {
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
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, Counting) -> Result<Option<Reply>, End>)]
pub(super) fn count(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, base: u32, counting: Counting) -> Result<Option<Reply>, End> {
    if counting == Counting::Unchanged {
        return Ok(None);
    }
    if let Some(reply) = needs::loader_enter(ctx)? {
        return Ok(Some(reply));
    }
    let module = needs::modules_mut(ctx).iter_mut().find(|loaded| loaded.base == base).ok_or(state("読み込んだ DLL が無い"))?;
    (module.loads, module.pinned) = counted(module.loads, module.pinned, counting).ok_or(unsupported(api, Kernel32Case::LoadCountOverflow))?;
    needs::loader_leave(ctx)?;
    Ok(None)
}

/// 終わるスレッドが放すゲストの DLL `base` の数を一つ減らす (FreeLibraryAndExitThread)。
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
    let module = needs::modules_mut(ctx).iter_mut().find(|loaded| loaded.name == wanted).ok_or(state("読み込んだ DLL が無い"))?;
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
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, String, Search, Option<HostPath>) -> Result<Reply, End>)]
fn begin(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, wanted: String, search: Search, path: Option<HostPath>) -> Result<Reply, End> {
    let thread = ctx.thread();
    if let Some(reply) = needs::loader_enter(ctx)? {
        return Ok(reply);
    }
    let needs = if path.is_some() { Vec::new() } else { vec![wanted.clone()] };
    let fetch = Fetch { root: wanted.clone(), search, found: BTreeMap::new(), needs, reading: None, refused: None };
    let row = called(crate::TABLES, api)?;
    ctx.dll_mut().loader.works.entry(thread).or_default().push(Work { api: row, phase: Phase::Fetch(fetch) });
    if let Some(path) = path
        && let Some(reply) = open(ctx, api, &wanted, &path)?
    {
        return Ok(reply);
    }
    advance(ctx)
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
    let modules = needs::modules_mut(ctx);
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
    let api = called(crate::TABLES, API)?;
    ctx.dll_mut().loader.works.entry(thread).or_default().push(Work { api, phase });
    detach(ctx)
}
