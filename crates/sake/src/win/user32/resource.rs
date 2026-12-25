//! 資源 (user32 の `LoadImageA`・`LoadStringA/W`)。
//!
//! 資源のディレクトリ (.rsrc) の無いモジュール (実行ファイルかゲストの DLL) から読もうとすると、
//! Windows と同じく名前を見ずに NULL と ERROR_RESOURCE_DATA_NOT_FOUND を返す (guest/image.golden)。
//! 資源のディレクトリのあるモジュールからは、共有の (LR_SHARED) 16x16 のアイコンだけを読む (guest/bgiwin.golden)。その他の像、
//! 系の像 (hinst が NULL)、ファイルからの読み込みは止める。

use sake_save::Save;
use sake_num::Clamped;
use crate::win::args::{DataLength, Extent, Flags, Hinstance, Number, ValueType};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::abi::{self, Guest};
use std::num::NonZeroU32;


use crate::win::api::{Api, api, unsupported};
use crate::win::kernel32::codepage::ansi;
use crate::win::error::WinError;
use crate::win::Reply;
use crate::end::End;
use crate::guest::{Va, host_len};
use crate::pe::Key;
use crate::run::CodePage;

#[cfg(kani)]
mod proofs;

/// 資源の関数。
pub static APIS: [Api; 3] = [
    api!(User32, "LoadImageA", load_image_a, loads Unmeasured),
    api!(User32, "LoadStringA", load_string_a, crate::win::api::FirstUse::BOTH),
    api!(User32, "LoadStringW", load_string_w, crate::win::api::FirstUse::WideString),
];

/// IMAGE_BITMAP・IMAGE_ICON・IMAGE_CURSOR の最大 (IMAGE_CURSOR)。
const IMAGE_LAST: u32 = 2;
/// IMAGE_ICON。
const IMAGE_ICON: u32 = 1;
/// 同じ像を分け合う (LR_SHARED)。
const LR_SHARED: u32 = 0x8000;
/// SM_CXSMICON・SM_CYSMICON。
const SMALL_ICON: u32 = 16;
/// ファイルから読む (LR_LOADFROMFILE)。
const LR_LOADFROMFILE: u32 = 0x0010;

/// モジュール (実行ファイルかゲストの DLL) の資源のディレクトリ。中身を引けるのは [`crate::win::Core::resources_of`]
/// だけ (欄はこの module の外から見えない)。資源の関数がそれぞれ実行ファイルと DLL の資源を引き分けると、
/// hInstance の扱い (NULL は実行ファイル、どのモジュールでもないハンドル) が関数ごとにずれる。
#[derive(Debug, Save)]
#[save(transparent)]
pub(in crate::win) struct ModuleResources(Option<crate::pe::Resources>);

impl ModuleResources {
    /// イメージから取り出した資源のディレクトリを持つ。
    pub(in crate::win) const fn hold_resources(resources: Option<crate::pe::Resources>) -> Self {
        Self(resources)
    }
}


/// そのハンドルは実行ファイルとゲストの DLL のどちらの基底でもない (資源を問う操作が拒んだ)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotModule;

impl crate::win::Core {
    /// 実行ファイルの資源。
    ///
    /// # 契約
    /// - 拒む: 資源のディレクトリが無ければ `None`
    /// - 後: [`Core::image_base`](crate::win::Core::image_base) のモジュールの資源 @test(sake::guests krkrpaths::the_default_host_matches_windows)
    #[must_use]
    pub const fn own_resources(&self) -> Option<&crate::pe::Resources> {
        self.image_resources.0.as_ref()
    }

    /// モジュールのハンドル `hinst` (実行ファイルかゲストの DLL の基底) の資源のディレクトリ。
    ///
    /// # 契約
    /// - 拒む: 実行ファイルとゲストの DLL のどちらの基底でもなければ `NotModule`
    /// - 後: そのモジュールの資源のディレクトリ (無ければ `None`) @test(sake::guests image::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    pub fn resources_of(&self, hinst: u32) -> Result<Option<&crate::pe::Resources>, NotModule> {
        if hinst == self.image_base {
            return Ok(self.image_resources.0.as_ref());
        }
        self.modules.iter().find(|loaded| loaded.base == hinst).map(|loaded| loaded.resources.0.as_ref()).ok_or(NotModule)
    }
}

/// LoadImageA の種類・大きさ・旗が、Windows 実機で測った共有の小さいアイコン (guest/bgiwin.golden の small.loaded) か。
///
/// # 契約
/// - 後: IMAGE_ICON で 16x16、旗が LR_SHARED だけなら真 @kani(user_shared_small_icon) @test(sake::guests bgiwin::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (比べるだけ)
const fn is_shared_small_icon(kind: u32, [width, height]: [u32; 2], flags: u32) -> bool {
    kind == IMAGE_ICON && width == SMALL_ICON && height == SMALL_ICON && flags == LR_SHARED
}

/// モジュールの資源の像を読む。
///
/// # 契約
/// - 拒む: hinst が NULL (系の像)、LR_LOADFROMFILE、IMAGE_BITMAP・IMAGE_ICON・IMAGE_CURSOR 以外の種類、資源のディレクトリのあるモジュールの [`is_shared_small_icon`] でない像と無い名前、[`super::rescursor::load_icon`] の拒むもの、どのモジュールでもないハンドルは `Unsupported`
/// - 後: 資源のディレクトリの無い実行ファイルとゲストの DLL は、名前に関わらず NULL と ERROR_RESOURCE_DATA_NOT_FOUND 。あるモジュールの共有の 16x16 のアイコンは [`super::rescursor::load_icon`] @test(sake::guests image::the_default_host_matches_windows) @test(sake::guests bgiwin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hinstance, Va, ValueType, Extent, Extent, Flags)) -> Result<Reply, End>)]
fn load_image_a(ctx: &mut Ctx<'_, '_, User>, (hinst, name, kind, cx, cy, flags): (Hinstance, Va, ValueType, Extent, Extent, Flags)) -> Result<Reply, End> {
    const API: &str = "LoadImageA";
    if hinst.0 == 0 {
        return Err(unsupported(API, User32Case::NullInstanceSystemImage));
    }
    if flags.0 & LR_LOADFROMFILE != 0 {
        return Err(unsupported(API, User32Case::LoadFromFile));
    }
    if kind.0 > IMAGE_LAST {
        return Err(unsupported(API, User32Case::OtherImageType));
    }
    let Ok(resources) = ctx.core().resources_of(hinst.0) else {
        return Err(unsupported(API, User32Case::NotImageHandle));
    };
    if resources.is_some() {
        if is_shared_small_icon(kind.0, [cx.0, cy.0].map(i32::cast_unsigned), flags.0) {
            return super::rescursor::load_icon(ctx, super::Encoding::Ansi, API, (hinst, name), super::cursor::IconSize::Small);
        }
        return Err(unsupported(API, User32Case::ModuleImageWithResources));
    }
    ctx.fail(WinError::RESOURCE_DATA_NOT_FOUND, 0)
}

/// 文字列の表の資源の種類 (RT_STRING)。
const RT_STRING: u16 = 6;
/// 文字列の表の一つの塊の文字列の数。
const BLOCK: u32 = 16;
/// 文字列の表の塊として読む大きさの上限 (16 個の、長さ 65535 の文字列)。
const BLOCK_LIMIT: u32 = 16 * (2 + 2 * 0xFFFF);

/// 資源を共有する二つの入り口。新しい W だけは塊の 16 個すべての境界を確かめる。
#[derive(Clone, Copy)]
enum StringApi {
    Ansi,
    Wide,
}

impl StringApi {
    /// 止まった理由に載せる入り口の名前。
    const fn name(self) -> &'static str {
        match self {
            Self::Ansi => "LoadStringA",
            Self::Wide => "LoadStringW",
        }
    }
}

/// 文字列の資源を ANSI のバイトで読む。
///
/// # 契約
/// - 拒む: 実行ファイルとゲストの DLL でないハンドル、資源のディレクトリか文字列の表の無いモジュール、複数の言語のある塊、壊れた塊、ANSI にできない文字、932 で ASCII でない文字列の切り詰め、負の長さ、長さ 0 で無い文字列、書けない受け取り先は `Unsupported`
/// - 後: hinst が NULL なら実行ファイル。番号の文字列 (塊の言語が一つならその言語) を ANSI にして、長さ - 1 バイトまでと 0 を書き、書いたバイト数 (0 を除く) を返す。長さ 0 は何も書かずに -1。塊の中の空きは 0 を書いて 0、塊が無ければ 0 を書いて 0 と ERROR_RESOURCE_NAME_NOT_FOUND。他は最後のエラーを変えない @test(sake::guests loadstr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 文字列を書いた後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hinstance, Number, Va, DataLength)) -> Result<Reply, End>)]
fn load_string_a(ctx: &mut Ctx<'_, '_, User>, (hinst, id, buffer, size): (Hinstance, Number, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "LoadStringA";
    let size = i32::from_ne_bytes(size.0.to_ne_bytes());
    let Ok(room) = u32::try_from(size) else {
        return Err(unsupported(API, User32Case::NegativeLength));
    };
    let text = string_resource(StringApi::Ansi, ctx, hinst.0, id.0)?;
    if room == 0 {
        return match text {
            Some(text) if !text.is_empty() => Ok(Reply::Return(u32::MAX)),
            _ => Err(unsupported(API, User32Case::ZeroLengthMissingString)),
        };
    }
    let units = text.as_deref().unwrap_or_default();
    let bytes = ansi(units, ctx.core().code_page).ok_or(unsupported(API, User32Case::CharNotAnsi))?;
    let keep = usize::clamped(room.saturating_sub(1)).min(bytes.len());
    if keep < bytes.len() && ctx.core().code_page == CodePage::Japanese && !units.iter().all(|unit| *unit < 0x80) {
        return Err(unsupported(API, User32Case::TruncateNonAscii932));
    }
    let mut written = bytes.get(..keep).unwrap_or_default().to_vec();
    written.push(0);
    if abi::write_bytes(ctx.core().process, ctx.env(), buffer, &written).or_fault()?.is_err() {
        return Err(unsupported(API, User32Case::UnwritableReceiver));
    }
    let count = u32::try_from(keep).map_err(|_| unsupported(API, User32Case::StringOver4GiB))?;
    match text {
        None => ctx.fail(WinError::RESOURCE_NAME_NOT_FOUND, 0),
        Some(_) => Ok(Reply::Return(count)),
    }
}

/// 文字列の資源を UTF-16 のコード単位で写す。Windows の確認元は固定版 kikizake の res-32。
///
/// # 契約
/// - 拒む: 負の長さ、長さ 0 のポインター返却、無効なハンドル、資源の無いモジュール、複数の言語のある塊、壊れた塊、書けない受け取り先は `Unsupported` @test(sake::loadstrw loadstrw::unsupported_forms_stop_without_returning_to_the_guest)
/// - 後: hinst が NULL なら実行ファイル。指定した UTF-16 を最大 cch - 1 単位と終端 0 だけ写し、書いた単位数 (終端を除く) を返す。塊の中の空きは 0 を書いて 0、塊が無ければ 0 を書いて 0 と ERROR_RESOURCE_NAME_NOT_FOUND。他は最後のエラーを変えない @test(sake::loadstrw loadstrw::buffered_results_match_pinned_kikizake_observations)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書けない受け取り先の範囲は何も書かない。成功後の最後のエラーの設定で止まりうる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hinstance, Number, Va, DataLength)) -> Result<Reply, End>)]
fn load_string_w(ctx: &mut Ctx<'_, '_, User>, (hinst, id, buffer, size): (Hinstance, Number, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "LoadStringW";
    let room = u32::try_from(size.0.cast_signed()).map_err(|_| unsupported(API, User32Case::NegativeLength))?;
    let room = NonZeroU32::new(room).ok_or(unsupported(API, User32Case::ZeroLengthPointerReturn))?;
    let text = string_resource(StringApi::Wide, ctx, hinst.0, id.0)?;
    let units = text.as_deref().unwrap_or_default();
    let (bytes, count) = wide_bytes(units, room);
    abi::write_bytes(ctx.core().process, ctx.env(), buffer, &bytes).or_unsupported(API, User32Case::UnwritableReceiver)?;
    match text {
        None => ctx.fail(WinError::RESOURCE_NAME_NOT_FOUND, 0),
        Some(_) => Ok(Reply::Return(count)),
    }
}

/// 実際に写すコード単位数。長さの単位はバイトではなく、終端のための 1 単位を空ける。
///
/// # 契約
/// - 後: `len` と `room - 1` の小さい方 @test(wide_store_checks_the_written_range_before_mutating)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
fn wide_count(len: usize, room: NonZeroU32) -> u32 {
    u32::clamped(len).min(room.get().saturating_sub(1))
}

/// UTF-16LE の出力と終端のバイトと、終端を除く個数。一つの範囲として書くので、書けない所があれば何も書かない
/// (宣言された空き領域には触れない)。
///
/// # 契約
/// - 後: `wide_count` 個の単位と終端 0 の UTF-16LE のバイトと、終端を除く個数 @test(wide_store_checks_the_written_range_before_mutating)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
fn wide_bytes(units: &[u16], room: NonZeroU32) -> (Vec<u8>, u32) {
    let count = wide_count(units.len(), room);
    let mut bytes: Vec<u8> = units.iter().take(host_len(count)).flat_map(|unit| unit.to_le_bytes()).collect();
    bytes.extend_from_slice(&[0, 0]);
    (bytes, count)
}

/// 指定モジュールの RT_STRING。塊が無ければ `None`、在る塊の空きは空の配列。
///
/// # 契約
/// - 拒む: モジュールか文字列の資源の種類が無い、塊に複数の言語がある、塊が読めないか壊れている
/// - 後: 番号の下位 16 ビットによる塊と、その中の文字列の区別を保つ @test(sake::loadstrw loadstrw::buffered_results_match_pinned_kikizake_observations)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 資源を読む途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(StringApi, &mut Ctx<User>, u32, u32) -> Result<Option<Vec<u16>>, End>)]
fn string_resource(api: StringApi, ctx: &mut Ctx<'_, '_, User>, hinst: u32, id: u32) -> Result<Option<Vec<u16>>, End> {
    let name = api.name();
    let module = if hinst == 0 { ctx.core().image_base } else { hinst };
    let Ok(resources) = ctx.core().resources_of(module) else {
        return Err(unsupported(name, User32Case::NotImageHandle));
    };
    let Some(resources) = resources else {
        return Err(unsupported(name, User32Case::ModuleWithoutResources));
    };
    if !resources.has_kind(&Key::Id(RT_STRING)) {
        return Err(unsupported(name, User32Case::ModuleWithoutStringTable));
    }
    let block = u16::try_from(((id & 0xFFFF) / BLOCK).saturating_add(1)).map_err(|_| unsupported(name, User32Case::BlockNumber))?;
    match resources.languages(&Key::Id(RT_STRING), &Key::Id(block)) {
        [] => Ok(None),
        [data] => block_string(api, ctx, module, *data, id % BLOCK).map(Some),
        _ => Err(unsupported(name, User32Case::MultilingualStringTable)),
    }
}

/// モジュール `module` の文字列の表の塊 `data` の `index` 番目の文字列。
///
/// # 契約
/// - 前: `data` の RVA と大きさは読み込まれた `module` の PE イメージ内に収まる @caller
/// - 拒む: 塊が大きすぎる、読めない、A は対象まで、W は 16 個すべての境界を順に読めないなら `Unsupported`
/// - 後: 塊の `index` 番目の UTF-16。空の欄は空の配列 @test(sake::guests loadstr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 塊を読む途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(StringApi, &mut Ctx<User>, u32, crate::pe::Data, u32) -> Result<Vec<u16>, End>)]
fn block_string(api: StringApi, ctx: &mut Ctx<'_, '_, User>, module: u32, data: crate::pe::Data, index: u32) -> Result<Vec<u16>, End> {
    let name = api.name();
    if data.size > BLOCK_LIMIT {
        return Err(unsupported(name, User32Case::StringBlockTooLarge));
    }
    let mut bytes = vec![0u8; host_len(data.size)];
    // PE の資源表は RVA + 大きさをイメージ内に収め、module はその 32 ビット範囲の基底。
    // 従来通り VA を作り、Memory::read が指定範囲を改めて検査する。
    let at = Va::new(module.wrapping_add(data.rva));
    if abi::read_into(ctx.core().process, ctx.env(), at, &mut bytes).or_fault()?.is_err() {
        return Err(unsupported(name, User32Case::UnreadableStringBlock));
    }
    let (pairs, remainder) = bytes.as_chunks::<2>();
    if matches!(api, StringApi::Wide) && !remainder.is_empty() {
        return Err(unsupported(name, User32Case::BrokenStringBlock));
    }
    let units: Vec<u16> = pairs.iter().map(|pair| u16::from_le_bytes(*pair)).collect();
    let slots = match api {
        StringApi::Ansi => index.saturating_add(1),
        StringApi::Wide => BLOCK,
    };
    let text = block_entry(&units, index, slots).ok_or(unsupported(name, User32Case::BrokenStringBlock))?;
    Ok(text.to_vec())
}

/// 長さを先頭に持つ各欄から一つを選ぶ。空の欄と読めない欄を区別する。
///
/// # 契約
/// - 拒む: `slots` 欄までの長さや本文が範囲外、または `index` がその範囲外なら `None`
/// - 後: `index` 番目にある文字列の範囲、空の欄も含む @test(checked_entries_distinguish_empty_from_truncated)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
fn block_entry(mut units: &[u16], index: u32, slots: u32) -> Option<&[u16]> {
    let mut found = None;
    for slot in 0..slots {
        let (&len, body) = units.split_first()?;
        let (text, rest) = body.split_at_checked(usize::from(len))?;
        if slot == index {
            found = Some(text);
        }
        units = rest;
    }
    found
}

#[cfg(test)]
mod tests;
