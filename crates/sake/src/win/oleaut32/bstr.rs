//! BSTR (oleaut32 の `Sys*String*`)。
//!
//! Windows 実機 (guest/bstr.golden・guest/bstrmore.golden) で測った決まり:
//! - BSTR は 8 バイトの境の + 4 の番地で、前の 4 バイトに中身のバイトの数、中身の後に終わりの 0 を持つ。
//! - 元が NULL の SysAllocStringLen は中身を書かない (決まっていない)。SysReAllocStringLen は前の中身の短い方の長さを保つ。
//! - 元は入れ替える BSTR の中を指していてもよい。
//! - 成功は最後のエラーを 0 にする (SysFreeString も。NULL なら変えない)。長さが 0x80000000 以上なら最後のエラーを変えずに
//!   失敗し、ヒープに入らない長さは ERROR_NOT_ENOUGH_MEMORY。失敗した SysReAllocStringLen は前の BSTR を残す。
//! - SysAllocStringByteLen の長さはバイトの数で、奇数でもよい。[`MOST_BYTES`] を超えれば最後のエラーを変えずに失敗する。
//! - SysReAllocString の元が NULL なら、前の BSTR を放して NULL にし、TRUE を返す。

#[cfg(kani)]
mod proofs;

use crate::end::End;
use crate::guest::Va;
use crate::text::Wide;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::cases::Oleaut32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::oleaut32::Oleaut32;
use crate::win::{Reply, abi::{self, Guest}};

use super::answer::{E_OUTOFMEMORY, Stop, failed, settled, word_at};
use super::needs;

/// BSTR の関数。
pub static APIS: [Api; 8] = [
    api!(Oleaut32, "SysAllocString", sys_alloc_string),
    api!(Oleaut32, "SysAllocStringByteLen", sys_alloc_string_byte_len),
    api!(Oleaut32, "SysAllocStringLen", sys_alloc_string_len),
    api!(Oleaut32, "SysFreeString", sys_free_string),
    api!(Oleaut32, "SysReAllocString", sys_re_alloc_string),
    api!(Oleaut32, "SysReAllocStringLen", sys_re_alloc_string_len),
    api!(Oleaut32, "SysStringByteLen", sys_string_byte_len),
    api!(Oleaut32, "SysStringLen", sys_string_len),
];

/// 前の、バイトの数の語の大きさ。
const PREFIX: u32 = 4;
/// 長さの前の語と終わりの 0 を足した大きさ。
const EXTRA: u32 = 6;
/// ヒープに入らないと測った最も短い長さ (guest/bstr.golden の alloc.3fffffff)。
const TOO_LONG: u32 = 0x3FFF_FFFF;
/// ヒープに入らないと測った最も長い長さ (guest/bstr.golden の alloc.7ffffff0)。
const TOO_LONG_LAST: u32 = 0x7FFF_FFF0;
/// 長さとして断られる最も短い長さ。
const REFUSED: u32 = 0x8000_0000;

/// 長さ `length` (UTF-16 の単位) の BSTR の置き場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Room {
    /// 中身が `bytes` バイトで、置き場所が `size` バイト。
    Fits {
        /// 中身のバイトの数 (前の語に書く値)。
        bytes: u32,
        /// 前の語と終わりの 0 を足した大きさ。
        size: u32,
    },
    /// 長さとして断られる。
    Refused,
    /// ヒープに入らない。
    TooLong,
    /// Windows で測っていない。
    Unmeasured,
}

/// 長さ `length` の BSTR の置き場所。
///
/// # 契約
/// - 後: 0x80000000 以上は `Refused`、0x3FFFFFFF から 0x7FFFFFF0 は `TooLong`、その間の残りは `Unmeasured`。他は中身が長さの 2 倍、置き場所はそれに 6 を足したもの (32 ビットであふれない) @test(sake::guests bstr::the_default_host_matches_windows) @kani(oleaut_bstr_room)
///
/// 篩型で絞らない: 長さはどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32) -> Room)]
pub(super) const fn room(length: u32) -> Room {
    match length {
        REFUSED.. => Room::Refused,
        TOO_LONG..=TOO_LONG_LAST => Room::TooLong,
        0..TOO_LONG => {
            let bytes = length.saturating_mul(2);
            Room::Fits { bytes, size: bytes.saturating_add(EXTRA) }
        }
        _ => Room::Unmeasured,
    }
}

/// 断られない最も長いバイトの長さ (guest/bstrmore.golden の null.ffffffea)。
const MOST_BYTES: u32 = 0xFFFF_FFEA;

/// 中身が `bytes` バイトの BSTR の置き場所の大きさ。
///
/// # 契約
/// - 拒む: [`MOST_BYTES`] を超えれば `None`
/// - 後: 中身に、前の語と終わりの 0 を足した大きさ (32 ビットであふれない) @kani(oleaut_bstr_byte_room) @test(sake::guests bstrmore::the_default_host_matches_windows)
///
/// 篩型で絞らない: 長さはどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32) -> Option<u32>)]
const fn byte_room(bytes: u32) -> Option<u32> {
    if bytes <= MOST_BYTES { bytes.checked_add(EXTRA) } else { None }
}

/// BSTR `string` のヒープのブロックの先頭。
///
/// # 契約
/// - 拒む: NULL なら `None`
/// - 後: 前の語の番地 ([`string_of`] の逆) @test(sake::guests bstr::the_default_host_matches_windows) @kani(oleaut_bstr_block)
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットで回る)
#[flux_rs::spec(fn(u32) -> Option<u32>)]
const fn block_of(string: u32) -> Option<u32> {
    if string == 0 { None } else { Some(string.wrapping_sub(PREFIX)) }
}

/// ヒープのブロック `block` に置いた BSTR の番地。
///
/// # 契約
/// - 後: 前の語の後の番地 @test(sake::guests bstr::the_default_host_matches_windows) @kani(oleaut_bstr_block)
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットで回る)
#[flux_rs::spec(fn(u32) -> u32)]
const fn string_of(block: u32) -> u32 {
    block.wrapping_add(PREFIX)
}

/// 元の文字列 `text` の `bytes` バイト。NULL なら `None`。
///
/// # 契約
/// - 拒む: 読めなければ `api` の `End`
/// - 後: 上の中身 @test(sake::guests bstr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
///
/// 篩型で絞らない: 番地と長さはどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, u32, u32) -> Result<Option<Vec<u8>>, End>)]
fn source(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, text: u32, bytes: u32) -> Result<Option<Vec<u8>>, End> {
    if text == 0 {
        return Ok(None);
    }
    // 読めない長い元のためにホストのメモリを取らないよう、読めたところまでだけを伸ばす。
    let mut contents = Vec::new();
    let mut at = Va::new(text);
    let mut left = bytes;
    while left != 0 {
        let count = left.min(CHUNK);
        let mut chunk = vec![0u8; crate::guest::host_len(count)];
        if abi::read_into(ctx.process(), ctx.env(), at, &mut chunk).or_fault()?.is_err() {
            return Err(unsupported(api, Oleaut32Case::BstrUnreadable));
        }
        contents.extend_from_slice(&chunk);
        at = Va::new(at.get().wrapping_add(count));
        left = left.saturating_sub(count);
    }
    Ok(Some(contents))
}

/// 元の文字列を一度に読むバイトの数。
const CHUNK: u32 = 0x1_0000;

/// ヒープのブロック `block` を、中身が `bytes` バイトの BSTR にする。
///
/// # 契約
/// - 前: `block` は `bytes` + 6 バイト以上の使っているブロックの先頭 @caller
/// - 拒む: 書けなければ `api` の `End`
/// - 後: 前の語に `bytes`、`contents` があれば中身、終わりの 0 を書き、BSTR の番地を返す @test(sake::guests bstr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地と長さはどの値でも (ゲストのメモリへ書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, u32, u32, Option<Vec<u8>>) -> Result<u32, End>)]
fn fill(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, block: u32, bytes: u32, contents: Option<Vec<u8>>) -> Result<u32, End> {
    let string = string_of(block);
    let end = string.wrapping_add(bytes);
    let parts = [(block, bytes.to_le_bytes().to_vec()), (string, contents.unwrap_or_default()), (end, vec![0; 2])];
    for (at, part) in parts {
        if abi::write_bytes(ctx.process(), ctx.env(), Va::new(at), &part).or_fault()?.is_err() {
            return Err(unsupported(api, Oleaut32Case::BstrUnreadable));
        }
    }
    Ok(string)
}

/// 中身が `bytes` バイトの新しい BSTR。
///
/// # 契約
/// - 拒む: 断られる長さなら `None` (最後のエラーは元のまま)、ヒープに入らなければ `None` で ERROR_NOT_ENOUGH_MEMORY。kome の失敗なら `End`
/// - 後: 中身が `contents` (無ければ書かない) の BSTR で、最後のエラーは 0 @test(sake::guests bstrmore::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを取った後で書く途中で止まる
///
/// 篩型で絞らない: 長さはどの値でも (範囲を確かめる)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, u32, Option<Vec<u8>>) -> Result<Option<u32>, End>)]
fn make(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, bytes: u32, contents: Option<Vec<u8>>) -> Result<Option<u32>, End> {
    let Some(size) = byte_room(bytes) else { return Ok(None) };
    let Some(block) = needs::heap_alloc(ctx, size, false)? else {
        ctx.set_last_error(WinError::NOT_ENOUGH_MEMORY)?;
        return Ok(None);
    };
    let string = fill(ctx, api, block, bytes, contents)?;
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Some(string))
}

/// BSTR `string` のバイトの長さ。NULL は 0。
///
/// # 契約
/// - 拒む: 前の語を読めなければ access violation の答え、kome の失敗なら `End`
/// - 後: 前の語 @test(sake::guests bstrmore::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, u32) -> Result<u32, Stop>)]
fn length(ctx: &mut Ctx<'_, '_, Oleaut32>, string: u32) -> Result<u32, Stop> {
    block_of(string).map_or(Ok(0), |block| word_at(ctx, block))
}

/// BSTR `string` の写し。NULL は長さ 0 の BSTR になる。
///
/// # 契約
/// - 拒む: 取れなければ E_OUTOFMEMORY、長さを読めなければ access violation の答え。読めない中身と kome の失敗なら `End`
/// - 後: 同じバイトの長さと中身の新しい BSTR で、最後のエラーは 0 @test(sake::guests varhold::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを取った後で書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, u32) -> Result<u32, Stop>)]
pub(super) fn duplicate(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, string: u32) -> Result<u32, Stop> {
    let contents = contents(ctx, api, string)?;
    made(ctx, api, contents)
}

/// BSTR `string` の中身のバイト。NULL は空。
///
/// # 契約
/// - 拒む: 長さを読めなければ access violation の答え。読めない中身と kome の失敗なら `End`
/// - 後: 前の語の数だけのバイト @test(sake::guests varhold::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, u32) -> Result<Vec<u8>, Stop>)]
pub(super) fn contents(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, string: u32) -> Result<Vec<u8>, Stop> {
    let bytes = length(ctx, string)?;
    Ok(source(ctx, api, string, bytes)?.unwrap_or_default())
}

/// 中身が `contents` の新しい BSTR。
///
/// # 契約
/// - 拒む: 取れなければ E_OUTOFMEMORY の答え、kome の失敗なら `End`
/// - 後: 中身を写した BSTR で、最後のエラーは 0 @test(sake::guests varhold::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを取った後で書く途中で止まる
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, Vec<u8>) -> Result<u32, Stop>)]
pub(super) fn made(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, contents: Vec<u8>) -> Result<u32, Stop> {
    let bytes = u32::try_from(contents.len()).map_err(|_| failed(E_OUTOFMEMORY))?;
    make(ctx, api, bytes, Some(contents))?.ok_or(failed(E_OUTOFMEMORY))
}

/// BSTR `string` を放す。
///
/// # 契約
/// - 拒む: NULL でも BSTR でもない番地なら `api` の `End`
/// - 後: NULL なら何もしない (最後のエラーも変えない)。他はブロックを解放して最後のエラーを 0 にする @test(sake::guests bstr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 解放した後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ヒープが確かめる)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, u32) -> Result<(), End>)]
pub(super) fn release(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, string: u32) -> Result<(), End> {
    let Some(block) = block_of(string) else { return Ok(()) };
    if !needs::heap_free(ctx, block) {
        return Err(unsupported(api, Oleaut32Case::BstrNotAllocated));
    }
    ctx.set_last_error(WinError::SUCCESS)
}

/// NUL で終わる元 `text` の新しい BSTR。NULL は NULL。
///
/// # 契約
/// - 拒む: 取れなければ `None` で ERROR_NOT_ENOUGH_MEMORY、読めない元と kome の失敗なら `End`
/// - 後: NUL の前までの BSTR @test(sake::guests bstrmore::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを取った後で書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, u32) -> Result<Option<u32>, End>)]
fn from_text(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, text: u32) -> Result<Option<u32>, End> {
    let units = abi::read_wide(ctx.process(), ctx.env(), Va::new(text), usize::MAX).or_unsupported(api, Oleaut32Case::BstrUnreadable)?;
    let contents: Vec<u8> = units.map_or_else(Vec::new, Wide::into_units).iter().flat_map(|unit| unit.to_le_bytes()).collect();
    let Ok(bytes) = u32::try_from(contents.len()) else { return Ok(None) };
    make(ctx, api, bytes, Some(contents))
}

/// `SysAllocString(元)`。
///
/// # 契約
/// - 拒む: 読めない元と kome の失敗なら `End`
/// - 後: 元が NULL なら最後のエラーを変えずに NULL、他は [`from_text`] @test(sake::guests bstrmore::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを取った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (u32,)) -> Result<Reply, End>)]
fn sys_alloc_string(ctx: &mut Ctx<'_, '_, Oleaut32>, (text,): (u32,)) -> Result<Reply, End> {
    let made = if text == 0 { None } else { from_text(ctx, "SysAllocString", text)? };
    Ok(Reply::Return(made.unwrap_or(0)))
}

/// `SysAllocStringByteLen(元, バイトの長さ)`。
///
/// # 契約
/// - 拒む: 読めない元と kome の失敗なら `End`
/// - 後: [`make`]。元が NULL なら中身は書かない @test(sake::guests bstrmore::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを取った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (u32, u32)) -> Result<Reply, End>)]
fn sys_alloc_string_byte_len(ctx: &mut Ctx<'_, '_, Oleaut32>, (text, bytes): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "SysAllocStringByteLen";
    let contents = if byte_room(bytes).is_some() { source(ctx, API, text, bytes)? } else { None };
    Ok(Reply::Return(make(ctx, API, bytes, contents)?.unwrap_or(0)))
}

/// `SysReAllocString(BSTR の置き場所, 元)`。
///
/// # 契約
/// - 拒む: 触れられない置き場所は access violation の答え、読めない元、BSTR でない前の値と kome の失敗なら `End`
/// - 後: 新しい BSTR を置いてから前の BSTR を放し、TRUE。元が NULL なら NULL を置く。取れなければ前のまま FALSE @test(sake::guests bstrmore::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 新しい BSTR を取った後で止まる
/// - 順序: 元を写してから放す (元は前の BSTR の中を指せる)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (u32, u32)) -> Result<Reply, End>)]
fn sys_re_alloc_string(ctx: &mut Ctx<'_, '_, Oleaut32>, (place, text): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "SysReAllocString";
    let old = match ctx.read_or_raise::<u32>(Va::new(place))? {
        Ok(old) => old,
        Err(raised) => return Ok(raised),
    };
    let new = if text == 0 {
        0
    } else {
        let Some(made) = from_text(ctx, API, text)? else { return Ok(Reply::Return(FALSE)) };
        made
    };
    if let Err(raised) = ctx.write_or_raise(Va::new(place), &new.to_le_bytes())? {
        return Ok(raised);
    }
    release(ctx, API, old)?;
    Ok(Reply::Return(TRUE))
}

/// `SysStringByteLen(BSTR)`。
///
/// # 契約
/// - 拒む: 触れられない番地は access violation の答え、kome の失敗なら `End`
/// - 後: バイトの長さ。NULL は 0 @test(sake::guests bstrmore::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (u32,)) -> Result<Reply, End>)]
fn sys_string_byte_len(ctx: &mut Ctx<'_, '_, Oleaut32>, (string,): (u32,)) -> Result<Reply, End> {
    settled(length(ctx, string))
}

/// `SysStringLen(BSTR)`。
///
/// # 契約
/// - 拒む: 触れられない番地は access violation の答え、kome の失敗なら `End`
/// - 後: UTF-16 の単位の数 (奇数のバイトは切り捨て)。NULL は 0 @test(sake::guests bstrmore::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (u32,)) -> Result<Reply, End>)]
fn sys_string_len(ctx: &mut Ctx<'_, '_, Oleaut32>, (string,): (u32,)) -> Result<Reply, End> {
    settled(length(ctx, string).map(|bytes| bytes >> 1))
}

/// # 契約
/// - 拒む: 測っていない長さ ([`Room::Unmeasured`])、読めない元なら `End`
/// - 後: 新しい BSTR を取って元の中身 (NULL なら書かない) を写し、最後のエラーを 0 にして番地を返す。断られる長さは最後のエラーを変えずに NULL、ヒープに入らなければ ERROR_NOT_ENOUGH_MEMORY で NULL @test(sake::guests bstr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを取った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (u32, u32)) -> Result<Reply, End>)]
fn sys_alloc_string_len(ctx: &mut Ctx<'_, '_, Oleaut32>, (text, length): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "SysAllocStringLen";
    let (bytes, size) = match room(length) {
        Room::Fits { bytes, size } => (bytes, size),
        Room::Refused => return Ok(Reply::Return(0)),
        Room::TooLong => return ctx.fail(WinError::NOT_ENOUGH_MEMORY, 0),
        Room::Unmeasured => return Err(unsupported(API, Oleaut32Case::BstrLengthUnmeasured)),
    };
    let contents = source(ctx, API, text, bytes)?;
    let Some(block) = needs::heap_alloc(ctx, size, false)? else { return ctx.fail(WinError::NOT_ENOUGH_MEMORY, 0) };
    let string = fill(ctx, API, block, bytes, contents)?;
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(string))
}

/// # 契約
/// - 拒む: ヒープに入らないか測っていない長さ、読めない元、読み書きできない `place`、BSTR でない前の値、取り直せない大きさなら `End`
/// - 後: `place` の BSTR (NULL なら新しく取る) を長さ `length` に取り直し、元の中身 (NULL なら前の中身の短い方の長さを保つ) を写し、番地を `place` に書き、最後のエラーを 0 にして TRUE。断られる長さは何も変えずに FALSE @test(sake::guests bstr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 取り直した後で書く途中で止まる
/// - 順序: 元を読んでから取り直す (元は前の BSTR の中を指せる)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn sys_re_alloc_string_len(ctx: &mut Ctx<'_, '_, Oleaut32>, (place, text, length): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "SysReAllocStringLen";
    let (bytes, size) = match room(length) {
        Room::Fits { bytes, size } => (bytes, size),
        Room::Refused => return Ok(Reply::Return(FALSE)),
        Room::TooLong | Room::Unmeasured => return Err(unsupported(API, Oleaut32Case::BstrLengthUnmeasured)),
    };
    let old = ctx.read_or_raise::<u32>(Va::new(place))?.or(Err(unsupported(API, Oleaut32Case::BstrUnreadable)))?;
    let contents = source(ctx, API, text, bytes)?;
    let block = match block_of(old) {
        None => needs::heap_alloc(ctx, size, false)?,
        Some(old) if needs::heap_holds(ctx, old) => needs::heap_resize(ctx, old, size)?,
        Some(_) => return Err(unsupported(API, Oleaut32Case::BstrNotAllocated)),
    };
    let block = block.ok_or(unsupported(API, Oleaut32Case::BstrResizeFailed))?;
    let string = fill(ctx, API, block, bytes, contents)?;
    if abi::write_bytes(ctx.process(), ctx.env(), Va::new(place), &string.to_le_bytes()).or_fault()?.is_err() {
        return Err(unsupported(API, Oleaut32Case::BstrUnreadable));
    }
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(TRUE))
}

/// `text` の新しい BSTR。最後のエラーは変えない。
///
/// # 契約
/// - 拒む: ヒープに入らない長さなら `api` の `End`
/// - 後: `text` を持つ BSTR の番地 @test(sake::guests variant::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを取った後で書く途中で止まる
///
/// 篩型で絞らない: 番地と文字列はどの値でも (ゲストのメモリへ書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, &Wide) -> Result<u32, End>)]
pub(in crate::win) fn string(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, text: &Wide) -> Result<u32, End> {
    let contents: Vec<u8> = text.units().iter().flat_map(|unit| unit.to_le_bytes()).collect();
    let length = u32::try_from(text.units().len()).map_err(|_| unsupported(api, Oleaut32Case::BstrLengthUnmeasured))?;
    let Room::Fits { bytes, size } = room(length) else { return Err(unsupported(api, Oleaut32Case::BstrLengthUnmeasured)) };
    let block = needs::heap_alloc(ctx, size, false)?.ok_or(unsupported(api, Oleaut32Case::BstrLengthUnmeasured))?;
    fill(ctx, api, block, bytes, Some(contents))
}

/// # 契約
/// - 拒む: NULL でも BSTR でもない番地なら `End`
/// - 後: NULL なら何もしない (最後のエラーも変えない)。他はブロックを解放して最後のエラーを 0 にする @test(sake::guests bstr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 解放した後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (u32,)) -> Result<Reply, End>)]
fn sys_free_string(ctx: &mut Ctx<'_, '_, Oleaut32>, (string,): (u32,)) -> Result<Reply, End> {
    release(ctx, "SysFreeString", string)?;
    Ok(Reply::Return(0))
}
