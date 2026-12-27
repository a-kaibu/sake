//! 資源を引いて読む関数 (kernel32 の `FindResourceA`・`FindResourceExA`・`LoadResource`・`LockResource`・`SizeofResource`・
//! `FreeResource`, guest/findres.golden・guest/enumres.golden)。言語の選び方は [`sake_kernel32_core::resources`]。
//!
//! HRSRC はモジュールのイメージの中の葉 (`IMAGE_RESOURCE_DATA_ENTRY`) の番地、LoadResource の答えは内容の番地
//! (モジュール + 葉の OffsetToData)。LockResource はそれをそのまま返す。

use crate::guest::Va;
use crate::win::args::{Hglobal, Hinstance};
use crate::win::cases::Kernel32Case;
use crate::win::api::{Api, FALSE, api, unsupported};
use crate::win::error::WinError;
use crate::win::args::Number;
use crate::win::kernel32::nls::locale_of;
use crate::win::Core;
use crate::win::kernel32::resname::{Hash, caught_key_of, caught_wide_key_of};
use sake_kernel32_core::resources::{Picked, Screen, Wanted, pick};
use sake_num::Clamped as _;
use crate::pe::Key;
use crate::win::Reply;
use crate::end::End;
use crate::win::kernel32::folders::Chars;
use sake_isa::MemFault;
use crate::pe::Data;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// 資源を引いて読む関数。
pub static APIS: [Api; 8] = [
    api!(Kernel32, "FindResourceA", portable find_resource_a),
    api!(Kernel32, "FindResourceW", portable find_resource_w),
    api!(Kernel32, "FindResourceExA", find_resource_ex_a),
    api!(Kernel32, "FindResourceExW", find_resource_ex_w),
    api!(Kernel32, "LoadResource", load_resource),
    api!(Kernel32, "LockResource", lock_resource),
    api!(Kernel32, "SizeofResource", sizeof_resource),
    api!(Kernel32, "FreeResource", free_resource),
];

/// # 契約
/// - 拒む: `key_of` の拒む名前か種類、知らないモジュール、測っていない言語の組み合わせなら `Unsupported`
/// - 後: 在れば葉の番地を返し、最後のエラーは変えない。種類が無ければ ERROR_RESOURCE_TYPE_NOT_FOUND、名前が無ければ ERROR_RESOURCE_NAME_NOT_FOUND で NULL。名前を読めなければアクセス違反 @test(sake::guests findres::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Hinstance, Va, Va)) -> Result<Reply, End>)]
fn find_resource_a(ctx: &mut Ctx<'_, '_, Kernel32>, (module, name, kind): (Hinstance, Va, Va)) -> Result<Reply, End> {
    const API: &str = "FindResourceA";
    let (name, kind) = match read_keys(ctx, API, Chars::Ansi, (name, kind))? {
        Ok(keys) => keys,
        Err(reply) => return Ok(reply),
    };
    find(ctx, API, module.0, (&kind, &name), Wanted(0))
}

/// 言語を指定して引く。名前より先に種類を読む。
///
/// # 契約
/// - 拒む: [`key_of`] の拒む名前か種類と [`find`] の拒むもの
/// - 後: [`find`] の答え @test(sake::guests enumres::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Hinstance, Va, Va, Number)) -> Result<Reply, End>)]
fn find_resource_ex_a(ctx: &mut Ctx<'_, '_, Kernel32>, (module, kind, name, language): (Hinstance, Va, Va, Number)) -> Result<Reply, End> {
    const API: &str = "FindResourceExA";
    let (kind, name) = match read_keys(ctx, API, Chars::Ansi, (kind, name))? {
        Ok(keys) => keys,
        Err(reply) => return Ok(reply),
    };
    // 言語は WORD。
    find(ctx, API, module.0, (&kind, &name), Wanted(u16::clamped(language.0 & 0xFFFF)))
}

/// `FindResourceExA` の名前と種類を UTF-16 で受ける形。
///
/// # 契約
/// - 拒む: [`wide_key_of`] の拒む名前か種類と [`find`] の拒むもの
/// - 後: [`find`] の答え @test(sake::guests enumres::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Hinstance, Va, Va, Number)) -> Result<Reply, End>)]
fn find_resource_ex_w(ctx: &mut Ctx<'_, '_, Kernel32>, (module, kind, name, language): (Hinstance, Va, Va, Number)) -> Result<Reply, End> {
    const API: &str = "FindResourceExW";
    let (kind, name) = match read_keys(ctx, API, Chars::Wide, (kind, name))? {
        Ok(keys) => keys,
        Err(reply) => return Ok(reply),
    };
    // 言語は WORD。
    find(ctx, API, module.0, (&kind, &name), Wanted(u16::clamped(language.0 & 0xFFFF)))
}

/// `FindResourceA` と同じく、名前と種類を UTF-16 で受ける。
///
/// # 契約
/// - 拒む: [`wide_key_of`] の拒む名前か種類、知らないモジュール、測っていない言語の組み合わせなら `Unsupported`
/// - 後: `FindResourceA` と同じ (guest/findresw.golden の same_as_a) @test(sake::guests findresw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Hinstance, Va, Va)) -> Result<Reply, End>)]
fn find_resource_w(ctx: &mut Ctx<'_, '_, Kernel32>, (module, name, kind): (Hinstance, Va, Va)) -> Result<Reply, End> {
    const API: &str = "FindResourceW";
    let (name, kind) = match read_keys(ctx, API, Chars::Wide, (name, kind))? {
        Ok(keys) => keys,
        Err(reply) => return Ok(reply),
    };
    find(ctx, API, module.0, (&kind, &name), Wanted(0))
}

/// 名前の引数 `given` の鍵。名前を写すのは関数の中で受けるので、読めなければ ERROR_INVALID_PARAMETER で FALSE
/// (guest/rawptrk.golden の kernel と guarded)。
///
/// # 契約
/// - 拒む: [`caught_key_of`]・[`caught_wide_key_of`] の拒む名前
/// - 後: 鍵か、答え @test(sake::guests enumres::the_default_host_matches_windows) @test(sake::guests rawptrk::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Chars, Va) -> Result<Result<Key, Reply>, End>)]
pub fn read_key(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, given: Va) -> Result<Result<Key, Reply>, End> {
    let read = match chars {
        Chars::Ansi => caught_key_of(ctx.process(), ctx.env(), api, given.get(), Hash::Number)?,
        Chars::Wide => caught_wide_key_of(ctx.process(), ctx.env(), api, given.get(), Hash::Number)?,
    };
    Ok(match read {
        Ok(key) => Ok(key),
        Err(MemFault { .. }) => Err(ctx.fail(WinError::INVALID_PARAMETER, 0)?),
    })
}

/// 引数の並びの順に [`read_key`] で二つの鍵を読む。
///
/// # 契約
/// - 拒む: [`read_key`] の拒む名前
/// - 後: 二つの鍵か、答え @test(sake::guests enumres::the_default_host_matches_windows) @test(sake::guests rawptrk::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Chars, (Va, Va)) -> Result<Result<(Key, Key), Reply>, End>)]
fn read_keys(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, (first, second): (Va, Va)) -> Result<Result<(Key, Key), Reply>, End> {
    let mut keys = [Key::Id(0), Key::Id(0)];
    for (slot, given) in keys.iter_mut().zip([first, second]) {
        *slot = match read_key(ctx, api, chars, given)? {
            Ok(key) => key,
            Err(reply) => return Ok(Err(reply)),
        };
    }
    let [first, second] = keys;
    Ok(Ok((first, second)))
}

/// モジュール `module` の種類と名前の資源から、言語 `wanted` の葉を引く。
///
/// # 契約
/// - 拒む: [`lookup`] の拒むもの
/// - 後: 在れば葉の番地を返し、最後のエラーは変えない。無ければ [`lookup`] のエラーで NULL @test(sake::guests findres::the_default_host_matches_windows) @test(sake::guests enumres::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: モジュールの番地はどの値でも (資源の表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, (&Key, &Key), Wanted) -> Result<Reply, End>)]
fn find(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, module: u32, keys: (&Key, &Key), wanted: Wanted) -> Result<Reply, End> {
    match lookup(ctx.core(), api, module, keys, wanted)? {
        Ok(found) => Ok(Reply::Return(found.module.wrapping_add(found.data.entry))),
        Err(error) => ctx.fail(error, 0),
    }
}

/// 引けた資源: モジュールの基底 (NULL は実行ファイル) と、そのモジュールの中の葉。
#[derive(Clone, Copy, Debug)]
pub struct Found {
    /// モジュールの基底。
    pub module: u32,
    /// 葉。
    pub data: Data,
}

impl Found {
    /// 内容の番地 (LoadResource の答え)。
    ///
    /// # 契約
    /// - 後: モジュールの基底に葉の OffsetToData を足した番地 (2^32 で割った余り) @test(sake::guests findres::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: どの値でも (足すだけ)
    #[must_use]
    pub const fn content(self) -> u32 {
        self.module.wrapping_add(self.data.rva)
    }
}

/// モジュール `module` (NULL は実行ファイル) の種類 `kind`・名前 `name` の資源を、言語 `wanted` で引く。無ければ FindResource の残すエラー。
///
/// # 契約
/// - 拒む: 知らないモジュール、測っていない言語の組み合わせなら `Unsupported`
/// - 後: 葉か、資源のディレクトリが無ければ ERROR_RESOURCE_DATA_NOT_FOUND、種類が無ければ ERROR_RESOURCE_TYPE_NOT_FOUND、名前が無ければ ERROR_RESOURCE_NAME_NOT_FOUND、言語が無ければ ERROR_RESOURCE_LANG_NOT_FOUND @test(sake::guests findres::the_default_host_matches_windows) @test(sake::guests enumres::the_default_host_matches_windows) @test(sake::guests d3dxtexres::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: モジュールの番地はどの値でも (資源の表を引くだけ)
fn lookup(core: &Core, api: &'static str, module: u32, (kind, name): (&Key, &Key), wanted: Wanted) -> Result<Result<Found, WinError>, End> {
    let module = if module == 0 { core.image_base } else { module };
    let screen = Screen(u16::clamped(locale_of(core.code_page) & 0xFFFF));
    let resources = match core.resources_of(module) {
        Ok(Some(resources)) => resources,
        Ok(None) => return Ok(Err(WinError::RESOURCE_DATA_NOT_FOUND)),
        Err(_) => return Err(unsupported(api, Kernel32Case::NotImageHandle)),
    };
    if !resources.has_kind(kind) {
        return Ok(Err(WinError::RESOURCE_TYPE_NOT_FOUND));
    }
    let found = resources.languages(kind, name);
    if found.is_empty() {
        return Ok(Err(WinError::RESOURCE_NAME_NOT_FOUND));
    }
    let languages: Vec<u16> = found.iter().map(|data| data.language).collect();
    match pick(&languages, wanted, screen) {
        Picked::At(at) => {
            let data = found.get(at).ok_or(crate::win::state("選んだ言語の資源が無い"))?;
            Ok(Ok(Found { module, data: *data }))
        }
        Picked::Missing => Ok(Err(WinError::RESOURCE_LANG_NOT_FOUND)),
        Picked::Unmeasured => Err(unsupported(api, Kernel32Case::MultilingualResource)),
    }
}

/// 言語を指定しない [`lookup`] (FindResource)。
///
/// # 契約
/// - 拒む: [`lookup`] と同じ
/// - 後: [`lookup`] の言語 0 の答え @test(sake::guests d3dxtexres::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: モジュールの番地はどの値でも (資源の表を引くだけ)
pub fn lookup_neutral(core: &Core, api: &'static str, module: u32, keys: (&Key, &Key)) -> Result<Result<Found, WinError>, End> {
    lookup(core, api, module, keys, Wanted(0))
}

/// HRSRC `info` の指す、モジュール `module` の資源の在りか。
///
/// # 契約
/// - 拒む: `info` がモジュールの資源の葉の番地でなければ `None`
/// - 後: その資源の在りか @test(sake::guests findres::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
fn located(ctx: &Ctx<'_, '_, Kernel32>, module: u32, info: u32) -> Option<Data> {
    let module = if module == 0 { ctx.core().image_base } else { module };
    let entry = info.checked_sub(module)?;
    let Ok(Some(resources)) = ctx.core().resources_of(module) else {
        return None;
    };
    for (_, languages) in resources.all() {
        for data in languages {
            if data.entry == entry {
                return Some(*data);
            }
        }
    }
    None
}

/// # 契約
/// - 拒む: NULL でなく、モジュールの資源の葉でない HRSRC なら `Unsupported`
/// - 後: 資源の内容の番地を返し、最後のエラーは変えない。NULL の HRSRC は ERROR_INVALID_PARAMETER で NULL @test(sake::guests findres::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Hinstance, Va)) -> Result<Reply, End>)]
fn load_resource(ctx: &mut Ctx<'_, '_, Kernel32>, (module, info): (Hinstance, Va)) -> Result<Reply, End> {
    // NULL の HRSRC は ERROR_INVALID_PARAMETER で NULL (guest/findres.golden の load.null)。
    if info.get() == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    let Some(data) = located(ctx, module.0, info.get()) else {
        return Err(unsupported("LoadResource", Kernel32Case::NotResourceLeaf));
    };
    let module = if module.0 == 0 { ctx.core().image_base } else { module.0 };
    Ok(Reply::Return(Found { module, data }.content()))
}

/// # 契約
/// - 拒む: なし
/// - 後: `data` をそのまま返し、最後のエラーは変えない @test(sake::guests findres::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va,)) -> Result<Reply, End>)]
const fn lock_resource(_: &mut Ctx<'_, '_, Kernel32>, (data,): (Va,)) -> Result<Reply, End> {
    Ok(Reply::Return(data.get()))
}

/// # 契約
/// - 拒む: モジュールの資源の葉でない HRSRC なら `Unsupported`
/// - 後: 資源の内容のバイト数を返し、最後のエラーは変えない @test(sake::guests findres::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Hinstance, Va)) -> Result<Reply, End>)]
fn sizeof_resource(ctx: &mut Ctx<'_, '_, Kernel32>, (module, info): (Hinstance, Va)) -> Result<Reply, End> {
    let Some(data) = located(ctx, module.0, info.get()) else {
        return Err(unsupported("SizeofResource", Kernel32Case::NotResourceLeaf));
    };
    Ok(Reply::Return(data.size))
}

/// # 契約
/// - 拒む: なし
/// - 後: FALSE を返し、最後のエラーは変えない @test(sake::guests findres::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Hglobal,)) -> Result<Reply, End>)]
const fn free_resource(_: &mut Ctx<'_, '_, Kernel32>, _: (Hglobal,)) -> Result<Reply, End> {
    Ok(Reply::Return(FALSE))
}
