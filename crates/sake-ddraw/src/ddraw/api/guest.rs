//! ゲストの構造体と語の読み書き。

use super::*;

/// ゲストのメモリの `len` バイト。読めなければ扱わない使い方。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, u32) -> Result<Vec<u8>, End>)]
pub(in crate::ddraw) fn read_in(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, addr: u32, len: u32) -> Result<Vec<u8>, End> {
    abi::read_vec(ctx.process(), ctx.env(), Va::new(addr), host_len(len)).or_unsupported(api, DdrawCase::UnreadableArgs)
}

/// ゲストのメモリの `N` 個の 32 ビットの語 (小さい端)。読めなければ扱わない使い方。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32) -> Result<[u32; N], End>)]
pub(in crate::ddraw) fn read_words<const N: usize>(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, addr: u32) -> Result<[u32; N], End> {
    match abi::read_value::<[u32; N]>(ctx.process(), ctx.env(), Va::new(addr)).or_fault()? {
        Ok(words) => Ok(words),
        Err(_) => Err(unsupported(api, DdrawCase::UnreadableArgs)),
    }
}

/// `N` バイトの構造を零で作り、`fields` の (バイトの位置, 語) を小さい端で置く。
pub(in crate::ddraw) fn laid_out<const N: usize>(fields: &[(usize, u32)]) -> Result<[u8; N], End> {
    let mut out = [0u8; N];
    for &(at, word) in fields {
        out.get_mut(at..at.saturating_add(4)).ok_or(state("構造の欄の位置"))?.copy_from_slice(&word.to_le_bytes());
    }
    Ok(out)
}

/// ゲストのメモリへ 32 ビットの語 `words` を小さい端で並べて書く。書けなければ扱わない使い方。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, &[u32]) -> Result<(), End>)]
pub(in crate::ddraw) fn write_words(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, addr: u32, words: &[u32]) -> Result<(), End> {
    let bytes: Vec<u8> = sake::guest::le_bytes(words);
    write_out(ctx, api, addr, &bytes)
}

/// ゲストのメモリへ書く。書けなければ扱わない使い方。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, &[u8]) -> Result<(), End>)]
pub(in crate::ddraw) fn write_out(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, addr: u32, bytes: &[u8]) -> Result<(), End> {
    match abi::write_bytes(ctx.process(), ctx.env(), Va::new(addr), bytes).or_fault()? {
        Ok(()) => Ok(()),
        Err(_) => Err(unsupported(api, DdrawCase::UnwritableOut)),
    }
}

/// ゲストの 32 ビットの語を読む。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32) -> Result<u32, End>)]
pub(in crate::ddraw) fn read_word(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, addr: u32) -> Result<u32, End> {
    let bytes = read_in(ctx, api, addr, 4)?;
    let mut four = [0u8; 4];
    four.copy_from_slice(bytes.get(..4).ok_or(state("語の長さ"))?);
    Ok(u32::from_le_bytes(four))
}

/// RECT を読む (NULL なら `None`)。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32) -> Result<Option<Rect>, End>)]
pub(in crate::ddraw) fn read_rect(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, addr: u32) -> Result<Option<Rect>, End> {
    if addr == 0 {
        return Ok(None);
    }
    let bytes = read_in(ctx, api, addr, 16)?;
    let mut sixteen = [0u8; 16];
    sixteen.copy_from_slice(bytes.get(..16).ok_or(state("RECT の長さ"))?);
    Ok(Some(Rect::from_bytes(sixteen)))
}
