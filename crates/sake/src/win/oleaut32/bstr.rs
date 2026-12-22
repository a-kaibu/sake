//! BSTR (oleaut32 の `SysAllocStringLen`・`SysReAllocStringLen`・`SysFreeString`)。
//!
//! Windows 実機 (guest/bstr.golden) で測った決まり:
//! - BSTR は 8 バイトの境の + 4 の番地で、前の 4 バイトに中身のバイトの数、中身の後に終わりの 0 を持つ。
//! - 元が NULL の SysAllocStringLen は中身を書かない (決まっていない)。SysReAllocStringLen は前の中身の短い方の長さを保つ。
//! - 元は入れ替える BSTR の中を指していてもよい。
//! - 成功は最後のエラーを 0 にする (SysFreeString も。NULL なら変えない)。長さが 0x80000000 以上なら最後のエラーを変えずに
//!   失敗し、ヒープに入らない長さは ERROR_NOT_ENOUGH_MEMORY。失敗した SysReAllocStringLen は前の BSTR を残す。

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

use super::needs;

/// BSTR の関数。
pub static APIS: [Api; 3] = [
    api!(Oleaut32, "SysAllocStringLen", sys_alloc_string_len),
    api!(Oleaut32, "SysFreeString", sys_free_string),
    api!(Oleaut32, "SysReAllocStringLen", sys_re_alloc_string_len),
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
    let Some(block) = needs::heap_alloc(ctx, size)? else { return ctx.fail(WinError::NOT_ENOUGH_MEMORY, 0) };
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
        None => needs::heap_alloc(ctx, size)?,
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
    let block = needs::heap_alloc(ctx, size)?.ok_or(unsupported(api, Oleaut32Case::BstrLengthUnmeasured))?;
    fill(ctx, api, block, bytes, Some(contents))
}

/// BSTR `string` を解放する (SysFreeString と、VT_BSTR の VariantClear)。
///
/// # 契約
/// - 拒む: NULL でも BSTR でもない番地なら `api` の `End`
/// - 後: NULL なら何もしない (最後のエラーも変えない)。他はブロックを解放して最後のエラーを 0 にする @test(sake::guests bstr::the_default_host_matches_windows) @test(sake::guests variant::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 解放した後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ヒープの表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, u32) -> Result<(), End>)]
pub(super) fn discard(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, string: u32) -> Result<(), End> {
    let Some(block) = block_of(string) else { return Ok(()) };
    if !needs::heap_free(ctx, block) {
        return Err(unsupported(api, Oleaut32Case::BstrNotAllocated));
    }
    ctx.set_last_error(WinError::SUCCESS)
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
    discard(ctx, "SysFreeString", string)?;
    Ok(Reply::Return(0))
}
