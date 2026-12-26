//! HGLOBAL の上の流れの状態と動き (IStream の方法 [`super::stream`] と、流れを読む他の DLL が使う)。
//!
//! 一つの中身 ([`Shared`]) を、CreateStreamOnHGlobal の流れと、その Clone の流れが分け合う。位置は流れごとにある ([`View`])。
//! 全て Windows 実機 (guest/olestream.golden・guest/olepicpos.golden) で測った。
//! - 流れは作ったときの GlobalSize の大きさを覚える。後でゲストが HGLOBAL を大きくしても流れの大きさは変わらない。
//! - 中身に触れるときは GlobalLock と GlobalUnlock で挟む。鍵の無い動かせるブロックなら最後のエラーが 0 になる。触れない読み書き
//!   (0 バイト、終わりから先の読み) は最後のエラーを変えない。
//! - 終わりを越える書き込みは、書く分も入れたちょうどの大きさに GlobalReAlloc し、間は 0 になる。0 バイトの書き込みも、位置が
//!   終わりより先なら位置まで伸ばす。

use sake_ole32_core::place::{Block, Origin, Place, block_bytes};
use sake::win::ole32::flow::{Shared, Spot, View};
use sake::win::args::ComObject;
use kome::Resource;

use sake::end::End;
use sake::guest::{Va, host_len, len32};
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use sake::win::cases::Ole32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::ole32::Ole32;
use sake::win::state;

use super::needs;

/// 流れ `stream` の位置と中身。
///
/// # 契約
/// - 拒む: 流れでなければ `End`
/// - 後: 流れの位置と中身 @test(sake::guests olestream::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (表を引くだけ)
fn found(ole32: &Ole32, api: &'static str, stream: u32) -> Result<(View, Shared), End> {
    let view = ole32.streams.views.counted_value(stream).ok_or(unsupported(api, Ole32Case::NotStream))?;
    let shared = ole32.streams.shared.counted_value(view.shared).ok_or(state("流れの中身が無い"))?;
    Ok((view, shared))
}

/// 流れか。
///
/// # 契約
/// - 後: CreateStreamOnHGlobal か Clone の作った、消えていない流れなら真 @test(sake::guests olepicture::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[must_use]
pub fn is_stream(ole32: &Ole32, stream: u32) -> bool {
    ole32.streams.views.counted_value(stream).is_some()
}

/// 流れ `stream` の位置と大きさ。
///
/// # 契約
/// - 拒む: 流れでなければ `End`
/// - 後: 位置と大きさ @test(sake::guests olestream::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (表を引くだけ)
pub(crate) fn place(ole32: &Ole32, api: &'static str, stream: u32) -> Result<(u32, u32), End> {
    let (view, shared) = found(ole32, api, stream)?;
    Ok((view.at(api)?, shared.size))
}

/// 流れの大きさ。
///
/// # 契約
/// - 拒む: 流れでなければ `End`
/// - 後: 流れの大きさ。位置が決まっていなくても答える @test(sake::guests wicstream::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
pub fn length(ole32: &Ole32, api: &'static str, stream: u32) -> Result<u32, End> {
    Ok(found(ole32, api, stream)?.1.size)
}

/// 流れの位置を、番号 `reader` の読み手だけが知る所にする。
///
/// # 契約
/// - 拒む: 流れでなければ `End`
/// - 後: 位置は `reader` の読み終えた所 @test(sake::guests wicframe::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, ComObject, u32) -> Result<(), End>)]
pub fn cast_off(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, stream: ComObject, reader: u32) -> Result<(), End> {
    let (view, _) = found(ctx.dll(), api, stream.0)?;
    ctx.dll_mut().streams.views.counted_put(stream.0, View { at: Spot::Adrift(reader), ..view })
}

/// 流れの位置。読み手だけが知る所なら、その読み手。
///
/// # 契約
/// - 拒む: 流れでなければ `End`
/// - 後: 位置 @test(sake::guests wicframe::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
pub fn spot(ole32: &Ole32, api: &'static str, stream: u32) -> Result<Spot<u32>, End> {
    Ok(found(ole32, api, stream)?.0.at)
}

/// 流れ `stream` のブロックの手。
///
/// # 契約
/// - 拒む: 流れでなければ `End`
/// - 後: 今のブロックの手 @test(sake::guests olestream::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (表を引くだけ)
pub(crate) fn memory(ole32: &Ole32, api: &'static str, stream: u32) -> Result<u32, End> {
    Ok(found(ole32, api, stream)?.1.memory)
}

/// ブロック `memory` の上の流れを、区画 `stream` に作る。
///
/// # 契約
/// - 前: `stream` は作ったばかりの IStream の区画 @caller
/// - 拒む: [`needs::contents`] の拒む手は `End`。中身の番号が尽きれば `Limit`
/// - 後: 参照 1・位置 0 で、大きさが今の GlobalSize の流れ @test(sake::guests olestream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — kernel32 の文脈を借りるだけで、流れの表は変えない
///
/// 篩型で絞らない: ゲストの手はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, u32, u32, bool) -> Result<(), End>)]
pub(crate) fn open(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, stream: u32, memory: u32, delete: bool) -> Result<(), End> {
    let size = needs::contents(ctx, api, memory)?.size;
    let streams = &mut ctx.dll_mut().streams;
    let number = streams.next;
    streams.next = number.checked_add(1).ok_or(End::Limit(Resource::Objects))?;
    streams.shared.counted_insert(number, Shared { memory, delete, size });
    streams.views.counted_insert(stream, View { shared: number, at: Spot::At(0) });
    Ok(())
}

/// 流れ `stream` と中身を分け合い、同じ位置から始まる流れを、区画 `twin` に作る。
///
/// # 契約
/// - 前: `twin` は作ったばかりの IStream の区画 @caller
/// - 拒む: 流れでなければ `End`。中身の参照の数があふれれば `Limit`
/// - 後: 参照 1 で、同じ中身・同じ位置の流れ @test(sake::guests olestream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, u32, u32) -> Result<(), End>)]
pub(crate) fn split(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, stream: u32, twin: u32) -> Result<(), End> {
    let (view, _) = found(ctx.dll(), api, stream)?;
    ctx.dll_mut().streams.shared.counted_add(view.shared)?;
    ctx.dll_mut().streams.views.counted_insert(twin, view);
    Ok(())
}

/// 流れ `stream` の参照を一つ増やす (IStream::AddRef と、流れを持つ他の DLL の物)。
///
/// # 契約
/// - 拒む: 流れでなければ `End`。数があふれれば `Limit`
/// - 後: 増やした後の数 @test(sake::guests olestream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, u32) -> Result<u32, End>)]
pub fn retain(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, stream: u32) -> Result<u32, End> {
    found(ctx.dll(), api, stream)?;
    ctx.dll_mut().streams.views.counted_add(stream)
}

/// 流れ `stream` の参照を一つ減らす (IStream::Release と、流れを持つ他の DLL の物)。
///
/// # 契約
/// - 拒む: 流れでなければ `End`
/// - 後: 残りの数。0 になれば流れを消し、分け合う流れが残っていなければ、fDeleteOnRelease のブロックを解放して最後のエラーを 0 にする @test(sake::guests olestream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 外した後で解放か最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, u32) -> Result<u32, End>)]
pub fn release(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, stream: u32) -> Result<u32, End> {
    found(ctx.dll(), api, stream)?;
    let (left, view) = ctx.dll_mut().streams.views.counted_release(stream)?;
    let Some(view) = view else { return Ok(left) };
    ctx.free_com_object(stream)?;
    let (_, shared) = ctx.dll_mut().streams.shared.counted_release(view.shared)?;
    if let Some(shared) = shared {
        if shared.delete {
            needs::free_block(ctx, api, shared.memory)?;
        }
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(left)
}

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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — kernel32 の文脈を借りるだけで、何も変えない
///
/// 篩型で絞らない: 位置と長さの関係はブロックの大きさによる (前の約束)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, Shared, u32, u32) -> Result<Room, End>)]
fn room_of(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, shared: Shared, at: u32, len: u32) -> Result<Room, End> {
    let block = needs::contents(ctx, api, shared.memory)?;
    let at = Place { at, size: shared.size }.inside(Block { start: block.at, size: block.size }).ok_or(unsupported(api, Ole32Case::StreamBlockShrunk))?;
    Ok(Room { at, len, resets_error: len != 0 && block.resets_error })
}

/// 流れ `stream` の位置から `count` バイトまでを、位置を変えずに読む。
///
/// # 契約
/// - 拒む: 流れでない、[`room_of`] の拒むものなら `End`
/// - 後: 位置から終わりまでの、`count` までのバイト。読めば最後のエラーが 0 になる (鍵の無い動かせるブロック) @test(sake::guests olestream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, u32, u32) -> Result<Vec<u8>, End>)]
fn peek(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, stream: u32, count: u32) -> Result<Vec<u8>, End> {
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
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (表を書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, u32, usize) -> Result<(), End>)]
fn pass(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, stream: u32, len: usize) -> Result<(), End> {
    let (view, shared) = found(ctx.dll(), api, stream)?;
    let at = len32(len).and_then(|len| Place { at: view.at.known()?, size: shared.size }.after(len)).ok_or(unsupported(api, Ole32Case::StreamOver4GiB))?;
    ctx.dll_mut().streams.views.counted_put(stream, View { at: Spot::At(at), ..view })
}

/// 流れ `stream` の位置から `count` バイトまでを読み、位置を進める。
///
/// # 契約
/// - 拒む: [`peek`] の拒むものなら `End`
/// - 後: [`peek`] のバイト。読んだ分だけ位置が進む @test(sake::guests olestream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`peek`] と同じ
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`read`] と同じ
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, u32) -> Result<Option<Vec<u8>>, End>)]
pub fn rest(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, stream: u32) -> Result<Option<Vec<u8>>, End> {
    if is_stream(ctx.dll(), stream) { read(ctx, api, ComObject(stream), u32::MAX).map(Some) } else { Ok(None) }
}

/// 流れ `from` の位置から `count` バイトまでを、流れ `to` の位置へ写す。
///
/// # 契約
/// - 拒む: どちらかが流れでない、[`peek`]・[`write`] の拒むものなら `End`
/// - 後: 写したバイトの数で、位置が終わりより先なら `None`。書いた後で `from` の位置を写した分だけ進める (同じ流れなら、書いて進んだ位置からさらに進む) @test(sake::guests olestream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書いた後で位置を進められずに止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを伸ばす途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書いた後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`room`] と [`fill`] と同じ
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, u32, &[u8]) -> Result<(), End>)]
pub fn write(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, stream: u32, bytes: &[u8]) -> Result<(), End> {
    let count = len32(bytes.len()).ok_or(unsupported(api, Ole32Case::StreamOver4GiB))?;
    let room = room(ctx, api, stream, count)?;
    fill(ctx, room, bytes)
}

/// IStream::Seek の求め。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seek {
    /// 移動量の下の語。
    pub by: u32,
    /// 起点の番号 (0 は始まり、1 は今の位置、2 は終わり)。
    pub origin: u32,
}

/// 流れ `stream` の位置を変える。
///
/// # 契約
/// - 拒む: 流れでなければ `End`
/// - 後: [`Place::moved`] の位置へ動かして `Some`。動けなければ位置はそのままで `None` @test(sake::guests olestream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, ComObject, Seek) -> Result<Option<u32>, End>)]
pub fn seek(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, ComObject(stream): ComObject, Seek { by, origin }: Seek) -> Result<Option<u32>, End> {
    let (view, shared) = found(ctx.dll(), api, stream)?;
    let origin = Origin(origin);
    let at = if origin.from_here() { view.at(api)? } else { 0 };
    let to = Place { at, size: shared.size }.moved(origin, by.cast_signed());
    if let Some(at) = to {
        ctx.dll_mut().streams.views.counted_put(stream, View { at: Spot::At(at), ..view })?;
    }
    Ok(to)
}

/// 流れ `stream` の大きさを `size` にする。
///
/// # 契約
/// - 拒む: 流れでない、ブロックを伸ばせない (Windows で測っていない) なら `End`
/// - 後: 流れの大きさが `size`、ブロックは `size` バイト (0 なら 1 バイト) で、伸びた所は 0。位置と最後のエラーは変えない @test(sake::guests olestream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを伸縮する途中で止まる
///
/// 篩型で絞らない: ゲストの引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, u32, u32) -> Result<(), End>)]
pub(crate) fn resize(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, stream: u32, size: u32) -> Result<(), End> {
    let (view, shared) = found(ctx.dll(), api, stream)?;
    resized(ctx, api, view.shared, shared, size).map(|_| ())
}

/// 番号 `number` の中身 `shared` の大きさを `size` にする。
///
/// # 契約
/// - 前: `number` は `shared` の番号 @caller
/// - 拒む: ブロックを伸縮できなければ `End`
/// - 後: ブロックを `size` バイト (0 なら 1 バイト) にして、手と大きさを覚え直した中身 @test(sake::guests olestream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを伸縮する途中で止まる
///
/// 篩型で絞らない: 大きさはどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, u32, Shared, u32) -> Result<Shared, End>)]
fn resized(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, number: u32, shared: Shared, size: u32) -> Result<Shared, End> {
    let memory = needs::resize_block(ctx, api, shared.memory, block_bytes(size))?;
    let shared = Shared { memory, size, ..shared };
    ctx.dll_mut().streams.shared.counted_put(number, shared)?;
    Ok(shared)
}
