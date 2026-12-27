//! ストリームの中身の読み書き。

use sake_ole32_core::place::{Block, Place};
use sake::win::ole32::flow::{Shared, Spot, View};
use sake::win::args::ComObject;
use sake::end::End;
use sake::guest::{Va, host_len, len32};
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use sake::win::cases::Ole32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::ole32::Ole32;
use sake::win::state;
use crate::needs;
use super::{found, is_stream, place, resized};

/// 流れの中身の、ゲストの中の場所。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Room {
    /// ブロックの中の場所。
    at: u32,
    /// バイト数。
    len: u32,
    /// 触れた後の GlobalUnlock が最後のエラーを 0 にするか。
    resets_error: bool,
}

/// 中身 `shared` の、位置 `at` からの `len` バイトの場所。
///
/// # 契約
/// - 前: `at + len` は流れの大きさ以下 @caller
/// - 拒む: ゲストが HGLOBAL を流れの大きさより小さくしていれば `End` (Windows はブロックの外を読み書きする)
/// - 後: ブロックの中の場所。0 バイトなら触れないので最後のエラーは変わらない @test(sake::guests olestream::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — kernel32 の文脈を借りるだけで、何も変えない
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, Shared, u32, u32) -> Result<Room, End>)]
pub(super) fn room_of(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, shared: Shared, at: u32, len: u32) -> Result<Room, End> {
    let block = needs::contents(ctx, api, shared.memory)?;
    let at = Place { at, size: shared.size }.inside(Block { start: block.at, size: block.size }).ok_or(unsupported(api, Ole32Case::StreamBlockShrunk))?;
    Ok(Room { at, len, resets_error: len != 0 && block.resets_error })
}

/// 流れ `stream` の位置から `count` バイトまでを、位置を変えずに読む。
///
/// # 契約
/// - 拒む: 流れでない、[`room_of`] の拒むものなら `End`
/// - 後: 位置から終わりまでの、`count` までのバイト。読めば最後のエラーが 0 になる (鍵の無い動かせるブロック) @test(sake::guests olestream::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, u32, u32) -> Result<Vec<u8>, End>)]
pub(super) fn peek(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, stream: u32, count: u32) -> Result<Vec<u8>, End> {
    let (view, shared) = found(ctx.dll(), api, stream)?;
    let at = view.at(api)?;
    let len = Place { at, size: shared.size }.readable(count);
    let room = room_of(ctx, api, shared, at, len)?;
    let mut bytes = vec![0; host_len(len)];
    if len != 0 && abi::read_into(ctx.process(), ctx.env(), Va::new(room.at), &mut bytes).or_fault()?.is_err() {
        return Err(state("流れのブロックを読めない"));
    }
    if room.resets_error {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(bytes)
}

/// 流れ `stream` の位置を `len` だけ進める。
///
/// # 契約
/// - 拒む: 流れでない、位置が 2^32 以上になるなら `End` (Windows で測っていない)
/// - 後: 位置が `len` だけ進む @test(sake::guests olestream::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, u32, usize) -> Result<(), End>)]
pub(super) fn pass(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, stream: u32, len: usize) -> Result<(), End> {
    let (view, shared) = found(ctx.dll(), api, stream)?;
    let at = len32(len).and_then(|len| Place { at: view.at.known()?, size: shared.size }.after(len)).ok_or(unsupported(api, Ole32Case::StreamOver4GiB))?;
    ctx.dll_mut().streams.views.counted_put(stream, View { at: Spot::At(at), ..view })
}

/// 流れ `stream` の位置から `count` バイトまでを読み、位置を進める。
///
/// # 契約
/// - 拒む: [`peek`] の拒むものなら `End`
/// - 後: [`peek`] のバイト。読んだ分だけ位置が進む @test(sake::guests olestream::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`peek`] と同じ
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, ComObject, u32) -> Result<Vec<u8>, End>)]
pub fn read(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, ComObject(stream): ComObject, count: u32) -> Result<Vec<u8>, End> {
    let bytes = peek(ctx, api, stream, count)?;
    pass(ctx, api, stream, bytes.len())?;
    Ok(bytes)
}

/// `stream` が流れなら、位置から終わりまでを読む (文書や絵を流れから読む他の DLL の物)。
///
/// # 契約
/// - 拒む: [`read`] の拒むものなら `End`
/// - 後: CreateStreamOnHGlobal の流れなら位置から終わりまでのバイトで、位置は終わりへ進む。他は None @test(sake::guests olepicpos::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`read`] と同じ
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, u32) -> Result<Option<Vec<u8>>, End>)]
pub fn rest(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, stream: u32) -> Result<Option<Vec<u8>>, End> {
    if is_stream(ctx.dll(), stream) { read(ctx, api, ComObject(stream), u32::MAX).map(Some) } else { Ok(None) }
}

/// 流れ `from` の位置から `count` バイトまでを、流れ `to` の位置へ写す。
///
/// # 契約
/// - 拒む: どちらかが流れでない、[`peek`]・[`write`] の拒むものなら `End`
/// - 後: 写したバイトの数で、位置が終わりより先なら `None`。書いた後で `from` の位置を写した分だけ進める (同じ流れなら、書いて進んだ位置からさらに進む) @test(sake::guests olestream::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 書いた後で位置を進められずに止まる
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, u32, u32, u32) -> Result<Option<usize>, End>)]
pub(crate) fn copy(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, from: u32, to: u32, count: u32) -> Result<Option<usize>, End> {
    let (at, size) = place(ctx.dll(), api, from)?;
    place(ctx.dll(), api, to)?;
    if at > size {
        return Ok(None);
    }
    let bytes = peek(ctx, api, from, count)?;
    write(ctx, api, to, &bytes)?;
    pass(ctx, api, from, bytes.len())?;
    Ok(Some(bytes.len()))
}

/// 流れ `stream` の位置に `count` バイトを書く場所を空け、位置を進める。
///
/// # 契約
/// - 拒む: 流れでない、書いた後の終わりが 2^32 以上、ブロックを伸ばせない (どちらも Windows で測っていない)、[`room_of`] の拒むものなら `End`
/// - 後: 終わりを越えるなら、ブロックと流れの大きさを書いた後の終わりにする (間は 0)。位置を `count` だけ進め、書く場所を返す @test(sake::guests olestream::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, u32, u32) -> Result<Room, End>)]
pub(crate) fn room(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, stream: u32, count: u32) -> Result<Room, End> {
    let (view, shared) = found(ctx.dll(), api, stream)?;
    let at = view.at(api)?;
    let end = Place { at, size: shared.size }.after(count).ok_or(unsupported(api, Ole32Case::StreamOver4GiB))?;
    let shared = if end > shared.size { resized(ctx, api, view.shared, shared, end)? } else { shared };
    let room = room_of(ctx, api, shared, at, count)?;
    ctx.dll_mut().streams.views.counted_put(stream, View { at: Spot::At(end), ..view })?;
    Ok(room)
}

/// 空けた場所 `room` へ `bytes` を書く。
///
/// # 契約
/// - 前: `bytes` の長さは `room` のバイト数 @caller
/// - 拒む: 書けなければ `End` (ブロックはヒープの中なので内部の不変条件の違反)
/// - 後: 場所に `bytes` があり、書けば最後のエラーが 0 になる (鍵の無い動かせるブロック) @test(sake::guests olestream::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, Room, &[u8]) -> Result<(), End>)]
pub(crate) fn fill(ctx: &mut Ctx<'_, '_, Ole32>, room: Room, bytes: &[u8]) -> Result<(), End> {
    if len32(bytes.len()) != Some(room.len) {
        return Err(state("流れに空けた場所と書くバイトの数が違う"));
    }
    if room.len != 0 && abi::write_bytes(ctx.process(), ctx.env(), Va::new(room.at), bytes).or_fault()?.is_err() {
        return Err(state("流れのブロックへ書けない"));
    }
    if room.resets_error {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(())
}

/// 流れ `stream` の位置へ `bytes` を書き、位置を進める。
///
/// # 契約
/// - 拒む: 2^32 バイト以上、[`room`] の拒むものなら `End`
/// - 後: [`room`] で空けた場所に `bytes` がある @test(sake::guests olestream::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`room`] と [`fill`] と同じ
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, u32, &[u8]) -> Result<(), End>)]
pub fn write(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, stream: u32, bytes: &[u8]) -> Result<(), End> {
    let count = len32(bytes.len()).ok_or(unsupported(api, Ole32Case::StreamOver4GiB))?;
    let room = room(ctx, api, stream, count)?;
    fill(ctx, room, bytes)
}
