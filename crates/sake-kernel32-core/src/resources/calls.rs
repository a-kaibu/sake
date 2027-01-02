//! 資源を引いて読む関数 (`FindResourceA`・`FindResourceExA`・`LoadResource`・`LockResource`・`SizeofResource`・
//! `FreeResource`, guest/findres.golden・guest/enumres.golden)。言語の選び方は [`super`]。
//!
//! HRSRC はモジュールのイメージの中の葉 (`IMAGE_RESOURCE_DATA_ENTRY`) の番地、LoadResource の答えは内容の番地
//! (モジュール + 葉の OffsetToData)。LockResource はそれをそのまま返す。

use sake_winapi::encoding::Encoding;
use sake_num::{Absent, Clamped as _, OrAbsent as _};
use sake_pe::{Data, Key, Resources};
use sake_winapi::args::{Hglobal, Hinstance, Hrsrc, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::names::{Hash, key_at};
use super::{Picked, Screen, Wanted, pick, refused};
use crate::cases::Kernel32Case;
use crate::codepage::CodePage;
use crate::counts::Word;
use crate::locale::calls::threads::locale_of;
use crate::memory::regions::At as Offset;
use crate::word::FALSE;

#[cfg(test)]
mod tests;

/// ハンドルは実行ファイルとゲストの DLL のどちらの基底でも、データファイルのハンドルでもない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotModule;

/// 読み込まれたイメージの資源。
pub trait Images {
    /// 実行ファイルの基底。
    fn image_base(&self) -> u32;

    /// 既定の ANSI コードページ。
    fn code_page(&self) -> CodePage;

    /// ハンドル `module` のイメージの資源 (資源のディレクトリが無ければ `None`)。
    ///
    /// # Errors
    /// イメージのハンドルでなければ [`NotModule`]。
    fn resources_of(&self, module: u32) -> Result<Option<&Resources>, NotModule>;
}

/// 資源の関数の触る所。
pub trait Modules: Images {
    /// 呼んだプログラムのメモリ。
    fn guest(&mut self) -> Guest<'_>;
}

/// 引けた資源: モジュールの基底 (NULL は実行ファイル) と、そのモジュールの中の葉。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
    /// - 後: モジュールの基底に葉の OffsetToData を足した番地 (2^32 で割った余り) @test(sake::guests findres::the_default_host_matches_windows) @test(a_found_leaf_is_read_at_its_offset)
    #[must_use]
    pub const fn content(self) -> u32 {
        Offset { base: self.module, offset: self.data.rva }.address()
    }
}

/// ハンドル `module` のイメージを置いた基底 (データファイルのハンドルは印を除く)。
fn origin(module: u32) -> u32 {
    crate::datafile::base(module).absent(Absent::Omitted, module)
}

/// NULL を実行ファイルの基底にする。
fn based(images: &dyn Images, module: u32) -> u32 {
    if module == 0 { images.image_base() } else { module }
}

/// 名前の引数の鍵。名前を読むのは関数の中で受けるので、読めなければ ERROR_INVALID_PARAMETER で FALSE
/// (guest/rawptrk.golden の kernel と guarded)。
pub(super) fn read_key(state: &mut dyn Modules, width: Encoding, given: Va) -> Result<Result<Key, Answer>, Halt> {
    match key_at(state.guest(), (width, given.get()), Hash::Number) {
        Ok(key) => Ok(Ok(key)),
        Err(Halt::Fault(_)) => Ok(Err(Answer::fail(WinError::INVALID_PARAMETER, 0))),
        Err(other @ (Halt::Refused(_) | Halt::Exhausted(_) | Halt::Storage(_) | Halt::Broken(_))) => Err(other),
    }
}

/// 引数の並びの順に二つの鍵を読み、引いた葉の番地を返す。`(first, second)` の `order` が真なら最初が種類。
fn find(state: &mut dyn Modules, module: u32, (width, first, second): (Encoding, Va, Va), (kind_first, wanted): (bool, Wanted)) -> Result<Answer, Halt> {
    let first = match read_key(state, width, first)? {
        Ok(key) => key,
        Err(answer) => return Ok(answer),
    };
    let second = match read_key(state, width, second)? {
        Ok(key) => key,
        Err(answer) => return Ok(answer),
    };
    let keys = if kind_first { (&first, &second) } else { (&second, &first) };
    Ok(match lookup(state, module, keys, wanted)? {
        Ok(found) => Answer::new(Offset { base: found.module, offset: found.data.entry }.address()),
        Err(error) => Answer::fail(error, 0),
    })
}

/// モジュール `module` (NULL は実行ファイル) の種類 `kind`・名前 `name` の資源を、言語 `wanted` で引く。無ければ FindResource の残すエラー。
///
/// # 契約
/// - 拒む: 知らないモジュール、測っていない言語の組み合わせなら `Unsupported`
/// - 後: 葉か、資源のディレクトリが無ければ ERROR_RESOURCE_DATA_NOT_FOUND、種類が無ければ ERROR_RESOURCE_TYPE_NOT_FOUND、名前が無ければ ERROR_RESOURCE_NAME_NOT_FOUND、言語が無ければ ERROR_RESOURCE_LANG_NOT_FOUND @test(sake::guests findres::the_default_host_matches_windows) @test(sake::guests enumres::the_default_host_matches_windows) @test(sake::guests d3dxtexres::the_default_host_matches_windows)
///
/// # Errors
/// 知らないモジュールと測っていない言語の組み合わせは扱わない使い方。
pub fn lookup(images: &dyn Images, module: u32, (kind, name): (&Key, &Key), wanted: Wanted) -> Result<Result<Found, WinError>, Halt> {
    let module = based(images, module);
    let screen = Screen(u16::clamped(Word(locale_of(images.code_page())).low()));
    let resources = match images.resources_of(module) {
        Ok(Some(resources)) => resources,
        Ok(None) => return Ok(Err(WinError::RESOURCE_DATA_NOT_FOUND)),
        Err(NotModule) => return Err(refused(Kernel32Case::NotImageHandle)),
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
            let data = found.get(at).map(|data| Found { module: origin(module), data: *data });
            Ok(data.ok_or(WinError::RESOURCE_LANG_NOT_FOUND))
        }
        Picked::Missing => Ok(Err(WinError::RESOURCE_LANG_NOT_FOUND)),
        Picked::Unmeasured => Err(refused(Kernel32Case::MultilingualResource)),
    }
}

/// HRSRC `info` の指す、モジュール `module` の資源の在りか。
///
/// # 契約
/// - 拒む: `info` がモジュールの資源の葉の番地でなければ `None`
/// - 後: その資源の在りか @test(sake::guests findres::the_default_host_matches_windows)
fn located(images: &dyn Images, module: u32, info: u32) -> Option<Data> {
    let module = based(images, module);
    let resources = images.resources_of(module).ok().flatten()?;
    let start = origin(module);
    let entry = (info >= start).then(|| Offset { base: info, offset: start }.back())?;
    resources.all().flat_map(|(_, languages)| languages).find(|data| data.entry == entry).copied()
}

/// # 契約
/// - 拒む: `key_of` の拒む名前か種類、知らないモジュール、測っていない言語の組み合わせなら `Unsupported`
/// - 後: 在れば葉の番地を返し、最後のエラーは変えない。種類が無ければ ERROR_RESOURCE_TYPE_NOT_FOUND、名前が無ければ ERROR_RESOURCE_NAME_NOT_FOUND で NULL。名前を読めなければアクセス違反 @test(sake::guests findres::the_default_host_matches_windows)
///
/// # Errors
/// 扱わない使い方。
pub fn find_resource_a(state: &mut dyn Modules, (module, name, kind): (Hinstance, Va, Va)) -> Result<Answer, Halt> {
    find(state, module.0, (Encoding::Ansi, name, kind), (false, Wanted(0)))
}

/// `FindResourceA` と同じく、名前と種類を UTF-16 で受ける。
///
/// # 契約
/// - 拒む: [`wide_key_of`] の拒む名前か種類、知らないモジュール、測っていない言語の組み合わせなら `Unsupported`
/// - 後: `FindResourceA` と同じ (guest/findresw.golden の same_as_a) @test(sake::guests findresw::the_default_host_matches_windows)
///
/// # Errors
/// 扱わない使い方。
pub fn find_resource_w(state: &mut dyn Modules, (module, name, kind): (Hinstance, Va, Va)) -> Result<Answer, Halt> {
    find(state, module.0, (Encoding::Wide, name, kind), (false, Wanted(0)))
}

/// 言語を指定して引く。名前より先に種類を読む。
///
/// # 契約
/// - 拒む: [`key_of`] の拒む名前か種類と [`find`] の拒むもの
/// - 後: [`find`] の答え @test(sake::guests enumres::the_default_host_matches_windows)
///
/// # Errors
/// 扱わない使い方。
pub fn find_resource_ex_a(state: &mut dyn Modules, (module, kind, name, language): (Hinstance, Va, Va, Number)) -> Result<Answer, Halt> {
    // 言語は WORD。
    find(state, module.0, (Encoding::Ansi, kind, name), (true, Wanted(u16::clamped(Word(language.0).low()))))
}

/// `FindResourceExA` の名前と種類を UTF-16 で受ける形。
///
/// # 契約
/// - 拒む: [`wide_key_of`] の拒む名前か種類と [`find`] の拒むもの
/// - 後: [`find`] の答え @test(sake::guests enumres::the_default_host_matches_windows)
///
/// # Errors
/// 扱わない使い方。
pub fn find_resource_ex_w(state: &mut dyn Modules, (module, kind, name, language): (Hinstance, Va, Va, Number)) -> Result<Answer, Halt> {
    // 言語は WORD。
    find(state, module.0, (Encoding::Wide, kind, name), (true, Wanted(u16::clamped(Word(language.0).low()))))
}

/// # 契約
/// - 拒む: NULL でなく、モジュールの資源の葉でない HRSRC なら `Unsupported`
/// - 後: 資源の内容の番地を返し、最後のエラーは変えない。NULL の HRSRC は ERROR_INVALID_PARAMETER で NULL @test(sake::guests findres::the_default_host_matches_windows)
///
/// # Errors
/// 扱わない使い方。
pub fn load_resource(state: &dyn Modules, (module, info): (Hinstance, Hrsrc)) -> Result<Answer, Halt> {
    // NULL の HRSRC は ERROR_INVALID_PARAMETER で NULL (guest/findres.golden の load.null)。
    if info.0 == 0 {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    }
    let data = located(state, module.0, info.0).ok_or(refused(Kernel32Case::NotResourceLeaf))?;
    Ok(Answer::new(Found { module: origin(based(state, module.0)), data }.content()))
}

/// # 契約
/// - 拒む: モジュールの資源の葉でない HRSRC なら `Unsupported`
/// - 後: 資源の内容のバイト数を返し、最後のエラーは変えない @test(sake::guests findres::the_default_host_matches_windows)
///
/// # Errors
/// 扱わない使い方。
pub fn sizeof_resource(state: &dyn Modules, (module, info): (Hinstance, Hrsrc)) -> Result<Answer, Halt> {
    let data = located(state, module.0, info.0).ok_or(refused(Kernel32Case::NotResourceLeaf))?;
    Ok(Answer::new(data.size))
}

/// # 契約
/// - 後: `data` をそのまま返し、最後のエラーは変えない @test(sake::guests findres::the_default_host_matches_windows)
///
/// # Errors
/// 扱わない使い方。
pub fn lock_resource(_: &mut dyn Modules, (data,): (Hglobal,)) -> Result<Answer, Halt> {
    Ok(Answer::new(data.0))
}

/// # 契約
/// - 後: FALSE を返し、最後のエラーは変えない @test(sake::guests findres::the_default_host_matches_windows)
///
/// # Errors
/// 扱わない使い方。
pub fn free_resource(_: &mut dyn Modules, _: (Hglobal,)) -> Result<Answer, Halt> {
    Ok(Answer::new(FALSE))
}
