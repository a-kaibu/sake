//! HGLOBAL の上の流れの状態と動き (IStream の方法 [`super::stream`] と、流れを読む他の DLL が使う)。
//!
//! 一つの中身 ([`Shared`]) を、CreateStreamOnHGlobal の流れと、その Clone の流れが分け合う。位置は流れごとにある ([`View`])。
//! 全て Windows 実機 (guest/olestream.golden・guest/olepicpos.golden) で測った。
//! - 流れは作ったときの GlobalSize の大きさを覚える。後でゲストが HGLOBAL を大きくしても流れの大きさは変わらない。
//! - 中身に触れるときは GlobalLock と GlobalUnlock で挟む。鍵の無い動かせるブロックなら最後のエラーが 0 になる。触れない読み書き
//!   (0 バイト、終わりから先の読み) は最後のエラーを変えない。
//! - 終わりを越える書き込みは、書く分も入れたちょうどの大きさに GlobalReAlloc し、間は 0 になる。0 バイトの書き込みも、位置が
//!   終わりより先なら位置まで伸ばす。

use kome::Resource;

use crate::end::End;
use crate::guest::{Va, host_len, len32};
use crate::win::abi::{self, Guest};
use crate::win::api::unsupported;
use crate::win::cases::Ole32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::ole32::Ole32;
use crate::win::ole32::com::Counted;
use crate::win::state;

use super::needs;

/// 流れが分け合う中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Shared {
    /// 中身のブロックの手。固定のブロックは伸びると変わる。
    memory: u32,
    /// 最後の流れが消えるときに、ブロックを解放するか (fDeleteOnRelease)。
    delete: bool,
    /// 流れの大きさ。
    size: u32,
}

/// 一つの流れ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct View {
    /// 分け合う中身の番号。
    shared: u32,
    /// 位置。
    at: Spot<u32>,
}

/// 流れの位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Spot<T> {
    /// 先頭からのバイト数。
    At(T),
    /// 番号の読み手が Windows で読み終えた所。どこまで読んだかは測っていない。先頭か終わりからの Seek で決まる。
    Adrift(u32),
}

impl<T: Copy> Spot<T> {
    /// 決まっている位置。
    ///
    /// # 契約
    /// - 拒む: 読み手だけが知る位置は `None`
    /// - 後: 先頭からのバイト数 @test(sake::guests wicframe::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも (拒む)
    #[flux_rs::spec(fn(Self) -> Option<T>)]
    pub(in crate::win) const fn known(self) -> Option<T> {
        match self {
            Spot::At(at) => Some(at),
            Spot::Adrift(_) => None,
        }
    }
}

impl View {
    /// 流れの位置。
    ///
    /// # 契約
    /// - 拒む: 読み手だけが知る位置は `AdriftStream` で止まる
    /// - 後: 先頭からのバイト数 @test(sake::guests olestream::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも (拒む)
    #[flux_rs::spec(fn(Self, &str) -> Result<u32, End>)]
    fn at(self, api: &'static str) -> Result<u32, End> {
        self.at.known().ok_or(unsupported(api, Ole32Case::AdriftStream))
    }
}

/// 作った流れと、その中身。
#[derive(Debug, Default)]
pub(in crate::win) struct Streams {
    /// 流れ (COM の区画の番地から)。
    views: Counted<View>,
    /// 中身 (番号から)。参照の数は、分け合う流れの数。
    shared: Counted<Shared>,
    /// 次の中身の番号。
    next: u32,
}

/// 流れ `stream` の位置と中身。
///
/// # 契約
/// - 拒む: 流れでなければ `End`
/// - 後: 流れの位置と中身 @test(sake::guests olestream::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ole32, &str, u32) -> Result<(View, Shared), End>)]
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
#[flux_rs::spec(fn(&Ole32, u32) -> bool)]
pub(in crate::win) fn is_stream(ole32: &Ole32, stream: u32) -> bool {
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
#[flux_rs::spec(fn(&Ole32, &str, u32) -> Result<(u32, u32), End>)]
pub(in crate::win) fn place(ole32: &Ole32, api: &'static str, stream: u32) -> Result<(u32, u32), End> {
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
#[flux_rs::spec(fn(&Ole32, &str, u32) -> Result<u32, End>)]
pub(in crate::win) fn length(ole32: &Ole32, api: &'static str, stream: u32) -> Result<u32, End> {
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
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, u32, u32) -> Result<(), End>)]
pub(in crate::win) fn cast_off(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, stream: u32, reader: u32) -> Result<(), End> {
    let (view, _) = found(ctx.dll(), api, stream)?;
    ctx.dll_mut().streams.views.counted_put(stream, View { at: Spot::Adrift(reader), ..view })
}

/// 流れの位置。読み手だけが知る所なら、その読み手。
///
/// # 契約
/// - 拒む: 流れでなければ `End`
/// - 後: 位置 @test(sake::guests wicframe::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
#[flux_rs::spec(fn(&Ole32, &str, u32) -> Result<Spot<u32>, End>)]
pub(in crate::win) fn spot(ole32: &Ole32, api: &'static str, stream: u32) -> Result<Spot<u32>, End> {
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
#[flux_rs::spec(fn(&Ole32, &str, u32) -> Result<u32, End>)]
pub(super) fn memory(ole32: &Ole32, api: &'static str, stream: u32) -> Result<u32, End> {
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
pub(super) fn open(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, stream: u32, memory: u32, delete: bool) -> Result<(), End> {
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
pub(super) fn split(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, stream: u32, twin: u32) -> Result<(), End> {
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
pub(in crate::win) fn retain(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, stream: u32) -> Result<u32, End> {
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
pub(in crate::win) fn release(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, stream: u32) -> Result<u32, End> {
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
pub(super) struct Room {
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
    if block.size < shared.size {
        return Err(unsupported(api, Ole32Case::StreamBlockShrunk));
    }
    Ok(Room { at: block.at.wrapping_add(at), len, resets_error: len != 0 && block.resets_error })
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
    let len = readable(at, shared.size, count);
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
    let (view, _) = found(ctx.dll(), api, stream)?;
    let at = len32(len).and_then(|len| view.at.known()?.checked_add(len)).ok_or(unsupported(api, Ole32Case::StreamOver4GiB))?;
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
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, u32, u32) -> Result<Vec<u8>, End>)]
pub(in crate::win) fn read(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, stream: u32, count: u32) -> Result<Vec<u8>, End> {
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
pub(in crate::win) fn rest(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, stream: u32) -> Result<Option<Vec<u8>>, End> {
    if is_stream(ctx.dll(), stream) { read(ctx, api, stream, u32::MAX).map(Some) } else { Ok(None) }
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
pub(super) fn copy(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, from: u32, to: u32, count: u32) -> Result<Option<usize>, End> {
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
pub(super) fn room(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, stream: u32, count: u32) -> Result<Room, End> {
    let (view, shared) = found(ctx.dll(), api, stream)?;
    let at = view.at(api)?;
    let end = at.checked_add(count).ok_or(unsupported(api, Ole32Case::StreamOver4GiB))?;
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
pub(super) fn fill(ctx: &mut Ctx<'_, '_, Ole32>, room: Room, bytes: &[u8]) -> Result<(), End> {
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
pub(in crate::win) fn write(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, stream: u32, bytes: &[u8]) -> Result<(), End> {
    let count = len32(bytes.len()).ok_or(unsupported(api, Ole32Case::StreamOver4GiB))?;
    let room = room(ctx, api, stream, count)?;
    fill(ctx, room, bytes)
}

/// 流れ `stream` の位置を変える (`by` と `origin` は IStream::Seek の移動量の下の語と起点)。
///
/// # 契約
/// - 拒む: 流れでなければ `End`
/// - 後: [`sought`] の位置へ動かして `Some`。動けなければ位置はそのままで `None` @test(sake::guests olestream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, u32, u32, u32) -> Result<Option<u32>, End>)]
pub(in crate::win) fn seek(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, stream: u32, by: u32, origin: u32) -> Result<Option<u32>, End> {
    let (view, shared) = found(ctx.dll(), api, stream)?;
    let to = sought(origin, by, if origin == 1 { view.at(api)? } else { 0 }, shared.size);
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
pub(super) fn resize(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, stream: u32, size: u32) -> Result<(), End> {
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

/// 大きさ `size` の流れのブロックのバイト数。
///
/// # 契約
/// - 後: `size`。0 なら 1 @kani(ole_stream_answers) @test(sake::guests olestream::the_default_host_matches_windows)
#[flux_rs::spec(fn(u32[@size]) -> u32{n: n >= 1 && n >= size})]
pub(super) const fn block_bytes(size: u32) -> u32 {
    if size == 0 { 1 } else { size }
}

/// 位置 `at`、大きさ `size` の流れから、`count` バイトを頼まれて読めるバイト数。
///
/// # 契約
/// - 後: 位置から終わりまでと `count` の小さい方。終わりから先なら 0 @kani(ole_stream_places) @test(sake::guests olestream::the_default_host_matches_windows)
#[flux_rs::spec(fn(u32[@at], u32[@size], u32[@count]) -> u32{n: n <= count && n <= size})]
pub(super) const fn readable(at: u32, size: u32, count: u32) -> u32 {
    let left = size.saturating_sub(at);
    if left < count { left } else { count }
}

/// 起点 `origin` (0 は先頭、1 は位置 `at`、2 は終わり `size`) から `by` だけ動かした位置。
///
/// 移動量の上の語は見ない。先頭からは 2^31 未満だけ、他は符号付きの移動量で、2^32 を越えるか 0 を下回れば動けない。
///
/// # 契約
/// - 拒む: 動けない位置と、知らない起点は `None` (STG_E_SEEKERROR)
/// - 後: 動いた後の位置 @kani(ole_stream_places) @test(sake::guests olestream::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの引数はどの値でも (動けなければ `None`)
#[flux_rs::spec(fn(u32, u32, u32, u32) -> Option<u32>)]
pub(super) const fn sought(origin: u32, by: u32, at: u32, size: u32) -> Option<u32> {
    let by = by.cast_signed();
    match origin {
        0 => 0u32.checked_add_signed(by),
        1 => at.checked_add_signed(by),
        2 => size.checked_add_signed(by),
        3.. => None,
    }
}
