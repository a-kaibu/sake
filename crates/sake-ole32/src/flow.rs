//! HGLOBAL の上の流れの、他の DLL と関数の外側が使う動き。状態と計算は [`sake_ole32_core::hstream`]。

use sake::end::End;
use sake::guest::len32;
use sake::win::args::ComObject;
use sake::win::cases::Ole32Case;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::ole32::Ole32;
use sake::win::ole32::flow::Spot;
use sake::win::step::{Guest, ended};
use sake::win::step::Halt;
use sake_ole32_core::hstream::calls::{Seek as CoreSeek, seek_stream};
use sake_ole32_core::hstream::table::{Dropped, Shared};
use sake_ole32_core::hstream::transfer::{Room, Stretch, fill, pass, peek, room_of};
use sake_ole32_core::hstream::want::Held;
use sake_ole32_core::place::{Place, block_bytes};

use super::needs;

/// 流れか。
///
/// # 契約
/// - 後: CreateStreamOnHGlobal か Clone の作った、消えていない流れなら真 @test(sake::guests olepicture::the_default_host_matches_windows)
#[must_use]
pub fn is_stream(ole32: &Ole32, stream: u32) -> bool {
    ole32.streams.contains(stream)
}

/// 流れの大きさ。
///
/// # 契約
/// - 拒む: 流れでなければ `End`
/// - 後: 流れの大きさ。位置が決まっていなくても答える @test(sake::guests wicstream::the_default_host_matches_windows)
pub fn length(ole32: &Ole32, api: &'static str, stream: u32) -> Result<u32, End> {
    Ok(ole32.streams.found(stream).map_err(|halt| ended(api, halt))?.1.size)
}

/// 流れの位置を、番号 `reader` の読み手だけが知る所にする。
///
/// # 契約
/// - 拒む: 流れでなければ `End`
/// - 後: 位置は `reader` の読み終えた所 @test(sake::guests wicframe::the_default_host_matches_windows)
pub fn cast_off(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, stream: ComObject, reader: u32) -> Result<(), End> {
    ctx.dll_mut().streams.move_to(stream.0, Spot::Adrift(reader)).map_err(|halt| ended(api, halt))
}

/// 流れの位置。読み手だけが知る所なら、その読み手。
///
/// # 契約
/// - 拒む: 流れでなければ `End`
/// - 後: 位置 @test(sake::guests wicframe::the_default_host_matches_windows)
pub fn spot(ole32: &Ole32, api: &'static str, stream: u32) -> Result<Spot<u32>, End> {
    Ok(ole32.streams.found(stream).map_err(|halt| ended(api, halt))?.0.at)
}

/// ブロック `memory` の上の流れを、区画 `stream` に作る。
///
/// # 契約
/// - 前: `stream` は作ったばかりの IStream の区画 @caller
/// - 拒む: [`needs::contents`] の拒む手は `End`。中身の番号が尽きれば `Limit`
/// - 後: 参照 1・位置 0 で、大きさが今の GlobalSize の流れ @test(sake::guests olestream::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — kernel32 の文脈を借りるだけで、流れの表は変えない
pub(crate) fn open(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, stream: u32, memory: u32, delete: bool) -> Result<(), End> {
    let size = needs::contents(ctx, api, memory)?.size;
    ctx.dll_mut().streams.open(stream, Shared { memory, delete, size }).map_err(|halt| ended(api, halt))
}

/// 流れ `stream` の参照を一つ増やす (流れを持つ他の DLL の物)。
///
/// # 契約
/// - 拒む: 流れでなければ `End`。数があふれれば `Limit`
/// - 後: 増やした後の数 @test(sake::guests olestream::the_default_host_matches_windows)
pub fn retain(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, stream: u32) -> Result<u32, End> {
    ctx.dll_mut().streams.retain(stream).map_err(|halt| ended(api, halt))
}

/// 流れ `stream` の参照を一つ減らす (流れを持つ他の DLL の物)。
///
/// # 契約
/// - 拒む: 流れでなければ `End`
/// - 後: 残りの数。0 になれば流れを消し、分け合う流れが残っていなければ、fDeleteOnRelease のブロックを解放して最後のエラーを 0 にする @test(sake::guests olestream::the_default_host_matches_windows)
pub fn release(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, stream: u32) -> Result<u32, End> {
    match ctx.dll_mut().streams.release(stream).map_err(|halt| ended(api, halt))? {
        Dropped::Kept(left) => return Ok(left),
        Dropped::Stream => ctx.free_com_object(stream)?,
        Dropped::Content(content) => {
            ctx.free_com_object(stream)?;
            if content.delete {
                needs::free_block(ctx, api, content.memory)?;
            }
            ctx.set_last_error(WinError::SUCCESS)?;
        }
    }
    Ok(0)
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
/// - 後: 動けた位置を `Some`。動けなければ位置はそのままで `None` @test(sake::guests olestream::the_default_host_matches_windows)
pub fn seek(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, ComObject(stream): ComObject, Seek { by, origin }: Seek) -> Result<Option<u32>, End> {
    seek_stream(&mut ctx.dll_mut().streams, stream, CoreSeek { by, origin }).map_err(|halt| ended(api, halt))
}

/// ブロック `memory` の今の場所。
fn held(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, memory: u32) -> Result<Held, End> {
    let block = needs::contents(ctx, api, memory)?;
    Ok(Held { start: block.at, size: block.size, resets_error: block.resets_error })
}

/// 呼んだプロセスのメモリで `touch` をして、最後のエラーを `room` の通りにする。
fn touching<T>(
    ctx: &mut Ctx<'_, '_, Ole32>,
    api: &'static str,
    room: Room,
    touch: impl FnOnce(&mut Guest<'_>) -> Result<T, Halt>,
) -> Result<T, End> {
    let got = touch(&mut needs::guest(ctx)).map_err(|halt| ended(api, halt))?;
    if room.resets_error {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(got)
}

/// 流れ `stream` の位置から `count` バイトまでを読み、位置を進める。
///
/// # 契約
/// - 拒む: 流れでない、ゲストが HGLOBAL を流れの大きさより小さくしていれば `End`
/// - 後: 位置から終わりまでの、`count` までのバイト。読んだ分だけ位置が進み、読めば最後のエラーが 0 になる @test(sake::guests olestream::the_default_host_matches_windows)
pub fn read(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, ComObject(stream): ComObject, count: u32) -> Result<Vec<u8>, End> {
    let (view, shared) = ctx.dll().streams.found(stream).map_err(|halt| ended(api, halt))?;
    let from = view.at().map_err(|halt| ended(api, halt))?;
    let len = Place { at: from, size: shared.size }.readable(count);
    let block = held(ctx, api, shared.memory)?;
    let room = room_of(block, Stretch { size: shared.size, from, len }).map_err(|halt| ended(api, halt))?;
    let bytes = touching(ctx, api, room, |guest| peek(guest, room))?;
    pass(&mut ctx.dll_mut().streams, ComObject(stream), len).map_err(|halt| ended(api, halt))?;
    Ok(bytes)
}

/// `stream` が流れなら、位置から終わりまでを読む (文書や絵を流れから読む他の DLL の物)。
///
/// # 契約
/// - 拒む: [`read`] の拒むものなら `End`
/// - 後: CreateStreamOnHGlobal の流れなら位置から終わりまでのバイトで、位置は終わりへ進む。他は None @test(sake::guests olepicpos::the_default_host_matches_windows)
pub fn rest(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, stream: u32) -> Result<Option<Vec<u8>>, End> {
    if is_stream(ctx.dll(), stream) { read(ctx, api, ComObject(stream), u32::MAX).map(Some) } else { Ok(None) }
}

/// 流れ `stream` の位置へ `bytes` を書き、位置を進める。
///
/// # 契約
/// - 拒む: 流れでない、2^32 バイト以上、ブロックを伸ばせない、ゲストが HGLOBAL を流れの大きさより小さくしていれば `End`
/// - 後: 終わりを越えるならブロックと流れの大きさを書いた後の終わりにして (間は 0)、`bytes` を書いた @test(sake::guests olestream::the_default_host_matches_windows)
pub fn write(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, stream: u32, bytes: &[u8]) -> Result<(), End> {
    let over = || unsupported(api, Ole32Case::StreamOver4GiB);
    let count = len32(bytes.len()).ok_or_else(over)?;
    let (view, mut shared) = ctx.dll().streams.found(stream).map_err(|halt| ended(api, halt))?;
    let from = view.at().map_err(|halt| ended(api, halt))?;
    let end = Place { at: from, size: shared.size }.after(count).ok_or_else(over)?;
    if end > shared.size {
        shared.memory = needs::resize_block(ctx, api, shared.memory, block_bytes(end))?;
        shared.size = end;
        ctx.dll_mut().streams.replace(view.shared, shared).map_err(|halt| ended(api, halt))?;
    }
    let block = held(ctx, api, shared.memory)?;
    let room = room_of(block, Stretch { size: shared.size, from, len: count }).map_err(|halt| ended(api, halt))?;
    pass(&mut ctx.dll_mut().streams, ComObject(stream), count).map_err(|halt| ended(api, halt))?;
    touching(ctx, api, room, |guest| fill(guest, room, bytes))
}
