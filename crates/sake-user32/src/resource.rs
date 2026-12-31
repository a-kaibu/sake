//! 資源 (user32 の `LoadImageA`・`LoadStringA/W`)。
//!
//! 資源のディレクトリ (.rsrc) の無いモジュール (実行ファイルかゲストの DLL) から読もうとすると、
//! Windows と同じく名前を見ずに NULL と ERROR_RESOURCE_DATA_NOT_FOUND を返す (guest/image.golden)。
//! 資源のディレクトリのあるモジュールからは、共有の (LR_SHARED) 16x16 のアイコンだけを読む (guest/bgiwin.golden)。その他の像、
//! 系の像 (hinst が NULL)、ファイルからの読み込みは止める。

use sake_user32_core::bits::string_block;
use sake_user32_core::loadstring::{self, LoadString, Text};
use sake_save::Save;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest as Caller, Keep};
use core::fmt::Debug;
use sake::win::args::{Extent, Flags, Hinstance, ValueType};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::User;
use sake::win::abi::{self, Guest};


use sake::win::api::{Api, unsupported};
use sake::win::error::WinError;
use sake::win::Reply;
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::pe::Key;

#[cfg(kani)]
mod proofs;

/// 資源の関数。
pub static APIS: [Api; 4] = [
    row!(User32, "LoadImageA", load_image_a, loads Unmeasured),
    row!(User32, "LoadImageW", load_image_w, loads Unmeasured),
    row!(User32, "LoadStringA", step(strings) LoadString<false>, crate::frame::FirstUse::BOTH),
    row!(User32, "LoadStringW", step(strings) LoadString<true>, crate::frame::FirstUse::WideString),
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

/// LoadImageA の種類・大きさ・旗が、Windows 実機で測った共有の小さいアイコン (guest/bgiwin.golden の small.loaded) か。
///
/// # 契約
/// - 後: IMAGE_ICON で 16x16、旗が LR_SHARED だけなら真 @kani(user_shared_small_icon) @test(sake::guests bgiwin::the_default_host_matches_windows)
const fn is_shared_small_icon(kind: u32, [width, height]: [u32; 2], flags: u32) -> bool {
    kind == IMAGE_ICON && width == SMALL_ICON && height == SMALL_ICON && flags == LR_SHARED
}

/// `LoadImageA(hinst, name, type, cx, cy, flags)`。
///
/// # 契約
/// - 後: [`load_image`] の ANSI の名前の呼び出し @test(sake::guests image::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hinstance, Va, ValueType, Extent, Extent, Flags)) -> Result<Reply, End>)]
fn load_image_a(ctx: &mut Ctx<'_, '_, User>, args: (Hinstance, Va, ValueType, Extent, Extent, Flags)) -> Result<Reply, End> {
    load_image(ctx, super::Encoding::Ansi, args)
}

/// `LoadImageW(hinst, name, type, cx, cy, flags)`。
///
/// # 契約
/// - 後: [`load_image`] の広い文字の名前の呼び出し @test(sake::guests loadimagew::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hinstance, Va, ValueType, Extent, Extent, Flags)) -> Result<Reply, End>)]
fn load_image_w(ctx: &mut Ctx<'_, '_, User>, args: (Hinstance, Va, ValueType, Extent, Extent, Flags)) -> Result<Reply, End> {
    load_image(ctx, super::Encoding::Wide, args)
}

/// モジュールの資源の像を読む。
///
/// # 契約
/// - 拒む: hinst が NULL (系の像)、LR_LOADFROMFILE、IMAGE_BITMAP・IMAGE_ICON・IMAGE_CURSOR 以外の種類、資源のディレクトリのあるモジュールの [`is_shared_small_icon`] でない像と無い名前、[`super::rescursor::load_icon`] の拒むもの、どのモジュールでもないハンドルは `Unsupported`
/// - 後: 資源のディレクトリの無い実行ファイルとゲストの DLL は、名前に関わらず NULL と ERROR_RESOURCE_DATA_NOT_FOUND 。あるモジュールの共有の 16x16 のアイコンは [`super::rescursor::load_icon`] @test(sake::guests image::the_default_host_matches_windows) @test(sake::guests bgiwin::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, super::Encoding, (Hinstance, Va, ValueType, Extent, Extent, Flags)) -> Result<Reply, End>)]
fn load_image(ctx: &mut Ctx<'_, '_, User>, encoding: super::Encoding, (hinst, name, kind, cx, cy, flags): (Hinstance, Va, ValueType, Extent, Extent, Flags)) -> Result<Reply, End> {
    let api = encoding.pick("LoadImageA", "LoadImageW");
    if hinst.0 == 0 {
        return Err(unsupported(api, User32Case::NullInstanceSystemImage));
    }
    if flags.0 & LR_LOADFROMFILE != 0 {
        return Err(unsupported(api, User32Case::LoadFromFile));
    }
    if kind.0 > IMAGE_LAST {
        return Err(unsupported(api, User32Case::OtherImageType));
    }
    let Ok(resources) = ctx.core().resources_of(hinst.0) else {
        return Err(unsupported(api, User32Case::NotImageHandle));
    };
    if resources.is_some() {
        if is_shared_small_icon(kind.0, [cx.0, cy.0].map(i32::cast_unsigned), flags.0) {
            return super::rescursor::load_icon(ctx, encoding, api, (hinst, name), super::cursor::IconSize::Small);
        }
        return Err(unsupported(api, User32Case::ModuleImageWithResources));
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
pub(crate) enum StringApi {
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

/// 文字列の資源の関数の借りる状態。
fn strings<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> loadstring::View<'a> {
    let process = ctx.process();
    let code_page = ctx.core().code_page;
    let (_, _, _, env) = ctx.layers();
    loadstring::View { code_page, guest: Caller::new(env, process) }
}

impl Carry<User> for Text {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<Option<Vec<u16>>, N>, End> {
        let api = if self.wide { StringApi::Wide } else { StringApi::Ansi };
        let text = string_resource(api, ctx, self.instance, self.id)?;
        Ok(Carried::Now(text, keep))
    }

    fn received(_: Arrived<'_>) -> Result<Option<Vec<u16>>, End> {
        Err(state("その場で済む文字列の資源の尋ねに、済んだ知らせが届いた"))
    }
}

/// 指定モジュールの RT_STRING。塊が無ければ `None`、在る塊の空きは空の配列。
///
/// # 契約
/// - 拒む: モジュールか文字列の資源の種類が無い、塊に複数の言語がある、塊が読めないか壊れている
/// - 後: 番号の下位 16 ビットによる塊と、その中の文字列の区別を保つ @test(sake::loadstrw loadstrw::buffered_results_match_pinned_kikizake_observations)
#[flux_rs::spec(fn(StringApi, &mut Ctx<User>, u32, u32) -> Result<Option<Vec<u16>>, End>)]
pub(crate) fn string_resource(api: StringApi, ctx: &mut Ctx<'_, '_, User>, hinst: u32, id: u32) -> Result<Option<Vec<u16>>, End> {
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
    let (block, place) = string_block(id);
    let block = u16::try_from(block).map_err(|_| unsupported(name, User32Case::BlockNumber))?;
    match resources.languages(&Key::Id(RT_STRING), &Key::Id(block)) {
        [] => Ok(None),
        [data] => block_string(api, ctx, module, *data, place).map(Some),
        _ => Err(unsupported(name, User32Case::MultilingualStringTable)),
    }
}

/// モジュール `module` の文字列の表の塊 `data` の `index` 番目の文字列。
///
/// # 契約
/// - 前: `data` の RVA と大きさは読み込まれた `module` の PE イメージ内に収まる @caller
/// - 拒む: 塊が大きすぎる、読めない、A は対象まで、W は 16 個すべての境界を順に読めないなら `Unsupported`
/// - 後: 塊の `index` 番目の UTF-16。空の欄は空の配列 @test(sake::guests loadstr::the_default_host_matches_windows)
#[flux_rs::spec(fn(StringApi, &mut Ctx<User>, u32, sake::pe::Data, u32) -> Result<Vec<u16>, End>)]
fn block_string(api: StringApi, ctx: &mut Ctx<'_, '_, User>, module: u32, data: sake::pe::Data, index: u32) -> Result<Vec<u16>, End> {
    let name = api.name();
    if data.size > BLOCK_LIMIT {
        return Err(unsupported(name, User32Case::StringBlockTooLarge));
    }
    let mut bytes = vec![0u8; host_len(data.size)];
    // PE の資源表は RVA + 大きさをイメージ内に収め、module はその 32 ビット範囲の基底。
    // 従来通り VA を作り、Memory::read が指定範囲を改めて検査する。
    let at = Va::new(sake_user32_core::masks::Rva { base: module, offset: data.rva }.address());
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
