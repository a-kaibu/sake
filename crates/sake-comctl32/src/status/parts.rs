//! SB_SETPARTS・SB_GETPARTS・SB_GETRECT と、区画の文字。

use super::*;
use sake::win::api::TRUE;

/// 区画の文字の長さの上限。
const TEXT_LIMIT: usize = 0x7FFF;

/// `words` を書く。
///
/// # 契約
/// - 拒む: 書けない番地なら `End`
/// - 後: 語を順に書く @test(sake::guests statusbar::the_default_host_matches_windows)
pub(super) fn write<const N: usize>(ctx: &mut Ctx<'_, '_, Comctl32>, at: u32, words: [u32; N]) -> Result<(), End> {
    let bytes = words.map(u32::to_le_bytes).concat();
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(at), &bytes).or_unsupported(API, Comctl32Case::StatusMessage)
}

/// SB_SETPARTS: `count` 個の右の端を読んで区画を替え、TRUE。
///
/// # 契約
/// - 拒む: 記録していない数と端、読めない番地なら `End`
/// - 後: 区画を替えて TRUE @test(sake::guests statusbar::the_default_host_matches_windows)
pub(super) fn set(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32, count: u32, list: u32) -> Result<Reply, End> {
    held(ctx.dll_mut(), hwnd)?;
    let refused = unsupported(API, Comctl32Case::StatusMessage);
    if count > status::LIMIT {
        return Err(refused);
    }
    let mut ends = Vec::new();
    let mut at = list;
    for _ in 0..count {
        let [end] = match ctx.read_or_raise::<[u32; 1]>(Va::new(at))? {
            Ok(words) => words,
            Err(reply) => return Ok(reply),
        };
        ends.push(end.cast_signed());
        at = at.wrapping_add(4);
    }
    if !status::measured(&ends) {
        return Err(refused);
    }
    held(ctx.dll_mut(), hwnd)?.set_ends(&ends);
    invalidate(ctx, hwnd, TRUE)
}

/// SB_GETPARTS: 区画の数を返し、`room` 個までの右の端を `list` に書く。
///
/// # 契約
/// - 拒む: 書けない番地なら `End`
/// - 後: 区画の数 @test(sake::guests statusbar::the_default_host_matches_windows)
pub(super) fn ends(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32, room: u32, list: u32) -> Result<Reply, End> {
    let ends: Vec<i32> = held(ctx.dll_mut(), hwnd)?.parts.iter().map(|part| part.end).collect();
    let mut at = list;
    for &end in ends.iter().take(sake::guest::host_len(room)) {
        write(ctx, at, [end.cast_unsigned()])?;
        at = at.wrapping_add(4);
    }
    Ok(Reply::Return(u32::try_from(ends.len()).map_err(|_| unsupported(API, Comctl32Case::StatusMessage))?))
}

/// SB_GETRECT: `index` 番目の区画の長方形を `out` に書いて TRUE。
///
/// # 契約
/// - 拒む: 書けない番地なら `End`
/// - 後: 区画があれば長方形を書いて TRUE、無ければ何も書かず FALSE @test(sake::guests statuspaint::the_default_host_matches_windows)
/// - 後: 長方形を書いて TRUE @test(sake::guests statusbar::the_default_host_matches_windows)
pub(super) fn rectangle(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32, index: u32, out: u32) -> Result<Reply, End> {
    let refused = unsupported(API, Comctl32Case::StatusMessage);
    let window = ctx.under().user.window(hwnd).ok_or(refused.clone())?;
    let size = extent(window.client());
    let sake_user32::Family::Child { parent, .. } = window.family else {
        return Err(refused);
    };
    let parent = ctx.under().user.window(parent.0).ok_or(refused.clone())?.style;
    let bar = held(ctx.dll_mut(), hwnd)?;
    let grip = status::grip(parent, bar.version6).ok_or(refused.clone())?;
    let rects = bar.rects(size, grip).ok_or(refused)?;
    let Some(&found) = rects.get(sake::guest::host_len(index)) else {
        return Ok(Reply::Return(0));
    };
    write(ctx, out, [found.left, found.top, found.right, found.bottom].map(i32::cast_unsigned))?;
    Ok(Reply::Return(TRUE))
}

/// SB_SETTEXTW: `index` 番目の区画の文字を番地 `text` の文字にする。NULL は空の文字。
///
/// # 契約
/// - 拒む: 描き方の旗 (下の 8 ビットの上) と、読めないか長すぎる文字なら `End`
/// - 後: 区画があれば文字を替えて TRUE、無ければ FALSE @test(sake::guests statusbar::the_default_host_matches_windows)
pub(super) fn set_text(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32, index: u32, text: u32) -> Result<Reply, End> {
    let refused = unsupported(API, Comctl32Case::StatusMessage);
    if index > 0xFF {
        return Err(refused);
    }
    let units = match units(ctx, text)? {
        Ok(units) => units,
        Err(reply) => return Ok(reply),
    };
    let bar = held(ctx.dll_mut(), hwnd)?;
    let Some(part) = bar.parts.get_mut(sake::guest::host_len(index)) else {
        return Ok(Reply::Return(0));
    };
    part.text = units;
    invalidate(ctx, hwnd, TRUE)
}

/// 番地 `text` の UTF-16 の文字 (NULL は空)。
///
/// # 契約
/// - 拒む: 長すぎる文字なら `End`
/// - 後: 文字。読めなければ access violation の答え @test(sake::guests statusbar::the_default_host_matches_windows)
pub(super) fn units(ctx: &mut Ctx<'_, '_, Comctl32>, text: u32) -> Result<Result<Vec<u16>, Reply>, End> {
    if text == 0 {
        return Ok(Ok(Vec::new()));
    }
    let at = ctx.at();
    match abi::read_wide(ctx.core().process, ctx.env(), Va::new(text), TEXT_LIMIT).or_raise(at)? {
        Ok(Some(found)) => Ok(Ok(found.units().to_vec())),
        Ok(None) => Err(unsupported(API, Comctl32Case::StatusMessage)),
        Err(reply) => Ok(Err(reply)),
    }
}

/// SB_GETTEXTLENGTHW と SB_GETTEXTW: `index` 番目の区画の文字の長さを返し、`out` が NULL でなければ文字を書く。
///
/// # 契約
/// - 拒む: 無い区画か書けない番地なら `End`
/// - 後: 文字の数 @test(sake::guests statusbar::the_default_host_matches_windows)
pub(super) fn text(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32, index: u32, out: Option<u32>) -> Result<Reply, End> {
    let refused = unsupported(API, Comctl32Case::StatusMessage);
    let found = held(ctx.dll_mut(), hwnd)?.parts.get(sake::guest::host_len(index)).ok_or(refused.clone())?.text.clone();
    let length = u32::try_from(found.len()).map_err(|_| refused)?;
    if let Some(out) = out {
        let bytes: Vec<u8> = found.into_iter().chain([0]).flat_map(u16::to_le_bytes).collect();
        abi::write_bytes(ctx.process(), ctx.env(), Va::new(out), &bytes).or_unsupported(API, Comctl32Case::StatusMessage)?;
    }
    Ok(Reply::Return(length))
}
