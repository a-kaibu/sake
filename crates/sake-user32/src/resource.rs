//! 資源 (user32 の `LoadImageA`・`LoadStringA/W`)。LoadImage の処理は [`sake_user32_core::imageload`]。

use sake_user32_core::bits::string_block;
use sake_user32_core::loadstring::{self, LoadString, Text};
use sake_save::Save;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest as Caller, Keep};
use core::fmt::Debug;
use sake_user32_core::imageload::{ImageAsk, ImageReply, Imaging, LoadImage};
use crate::cases::User32Case;
use sake_winapi::encoding::Encoding;
use sake::win::ctx::Ctx;
use crate::User;
use sake::win::abi::{self, Guest};


use sake::win::api::{Api, unsupported};
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::pe::Key;

/// 資源の関数。
pub static APIS: [Api; 4] = [
    row!(User32, "LoadImageA", step(imaging) LoadImage<false>, crate::frame::FirstUse::UNMEASURED, loads Unmeasured),
    row!(User32, "LoadImageW", step(imaging) LoadImage<true>, crate::frame::FirstUse::UNMEASURED, loads Unmeasured),
    row!(User32, "LoadStringA", step(strings) LoadString<false>, crate::frame::FirstUse::BOTH),
    row!(User32, "LoadStringW", step(strings) LoadString<true>, crate::frame::FirstUse::WideString),
];

/// 文字列の表の資源の種類 (RT_STRING)。
const RT_STRING: u16 = 6;
/// 文字列の表の一つの塊の文字列の数。
const BLOCK: u32 = 16;
/// 文字列の表の塊として読む大きさの上限 (16 個の、長さ 65535 の文字列)。
const BLOCK_LIMIT: u32 = 16 * (2 + 2 * 0xFFFF);

/// LoadImage の借りる状態。
fn imaging<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Imaging<'a> {
    let long_mode = ctx.view().is_wide();
    Imaging { loading: crate::icons::loading(ctx), long_mode }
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
        let api = if self.wide { Encoding::Wide } else { Encoding::Ansi };
        let text = string_resource(api, ctx, self.instance, self.id)?;
        Ok(Carried::Now(text, keep))
    }

    fn received(_: Arrived<'_>) -> Result<Option<Vec<u16>>, End> {
        Err(state("その場で済む文字列の資源の尋ねに、済んだ知らせが届いた"))
    }
}

impl Carry<User> for ImageAsk {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<ImageReply, N>, End> {
        Ok(match self {
            ImageAsk::Resource(ask) => ask.carry(ctx, keep)?.map(ImageReply::Resource),
            ImageAsk::Bitmap(ask) => ask.carry(ctx, keep)?.map(ImageReply::Bitmap),
        })
    }

    fn received(_: Arrived<'_>) -> Result<ImageReply, End> {
        Err(state("その場で済む画像の読み込みの頼みに、済んだ知らせが届いた"))
    }
}

/// 指定モジュールの RT_STRING。塊が無ければ `None`、在る塊の空きは空の配列。
///
/// # 契約
/// - 拒む: モジュールか文字列の資源の種類が無い、塊に複数の言語がある、塊が読めないか壊れている
/// - 後: 番号の下位 16 ビットによる塊と、その中の文字列の区別を保つ @test(sake::loadstrw loadstrw::buffered_results_match_pinned_kikizake_observations)
#[flux_rs::spec(fn(Encoding, &mut Ctx<User>, u32, u32) -> Result<Option<Vec<u16>>, End>)]
pub(crate) fn string_resource(api: Encoding, ctx: &mut Ctx<'_, '_, User>, hinst: u32, id: u32) -> Result<Option<Vec<u16>>, End> {
    let name = api.pick("LoadStringA", "LoadStringW");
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
#[flux_rs::spec(fn(Encoding, &mut Ctx<User>, u32, sake::pe::Data, u32) -> Result<Vec<u16>, End>)]
fn block_string(api: Encoding, ctx: &mut Ctx<'_, '_, User>, module: u32, data: sake::pe::Data, index: u32) -> Result<Vec<u16>, End> {
    let name = api.pick("LoadStringA", "LoadStringW");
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
    if matches!(api, Encoding::Wide) && !remainder.is_empty() {
        return Err(unsupported(name, User32Case::BrokenStringBlock));
    }
    let units: Vec<u16> = pairs.iter().map(|pair| u16::from_le_bytes(*pair)).collect();
    let slots = match api {
        Encoding::Ansi => index.saturating_add(1),
        Encoding::Wide => BLOCK,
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
