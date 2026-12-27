//! HGLOBAL の上の流れの状態と動き (IStream の方法 [`super::stream`] と、流れを読む他の DLL が使う)。
//!
//! 一つの中身 ([`Shared`]) を、CreateStreamOnHGlobal の流れと、その Clone の流れが分け合う。位置は流れごとにある ([`View`])。
//! 全て Windows 実機 (guest/olestream.golden・guest/olepicpos.golden) で測った。
//! - 流れは作ったときの GlobalSize の大きさを覚える。後でゲストが HGLOBAL を大きくしても流れの大きさは変わらない。
//! - 中身に触れるときは GlobalLock と GlobalUnlock で挟む。鍵の無い動かせるブロックなら最後のエラーが 0 になる。触れない読み書き
//!   (0 バイト、終わりから先の読み) は最後のエラーを変えない。
//! - 終わりを越える書き込みは、書く分も入れたちょうどの大きさに GlobalReAlloc し、間は 0 になる。0 バイトの書き込みも、位置が
//!   終わりより先なら位置まで伸ばす。

use sake_ole32_core::place::{Origin, Place, block_bytes};
use sake::win::ole32::flow::{Shared, Spot, View};
use sake::win::args::ComObject;
use kome::Resource;

use sake::end::End;
use sake::win::api::unsupported;
use sake::win::cases::Ole32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::ole32::Ole32;
use sake::win::state;

use super::needs;

mod io;
pub use io::{read, rest, write};
pub(crate) use io::{copy, room, fill};

/// 流れ `stream` の位置と中身。
///
/// # 契約
/// - 拒む: 流れでなければ `End`
/// - 後: 流れの位置と中身 @test(sake::guests olestream::the_default_host_matches_windows)
fn found(ole32: &Ole32, api: &'static str, stream: u32) -> Result<(View, Shared), End> {
    let view = ole32.streams.views.counted_value(stream).ok_or(unsupported(api, Ole32Case::NotStream))?;
    let shared = ole32.streams.shared.counted_value(view.shared).ok_or(state("流れの中身が無い"))?;
    Ok((view, shared))
}

/// 流れか。
///
/// # 契約
/// - 後: CreateStreamOnHGlobal か Clone の作った、消えていない流れなら真 @test(sake::guests olepicture::the_default_host_matches_windows)
#[must_use]
pub fn is_stream(ole32: &Ole32, stream: u32) -> bool {
    ole32.streams.views.counted_value(stream).is_some()
}

/// 流れ `stream` の位置と大きさ。
///
/// # 契約
/// - 拒む: 流れでなければ `End`
/// - 後: 位置と大きさ @test(sake::guests olestream::the_default_host_matches_windows)
pub(crate) fn place(ole32: &Ole32, api: &'static str, stream: u32) -> Result<(u32, u32), End> {
    let (view, shared) = found(ole32, api, stream)?;
    Ok((view.at(api)?, shared.size))
}

/// 流れの大きさ。
///
/// # 契約
/// - 拒む: 流れでなければ `End`
/// - 後: 流れの大きさ。位置が決まっていなくても答える @test(sake::guests wicstream::the_default_host_matches_windows)
pub fn length(ole32: &Ole32, api: &'static str, stream: u32) -> Result<u32, End> {
    Ok(found(ole32, api, stream)?.1.size)
}

/// 流れの位置を、番号 `reader` の読み手だけが知る所にする。
///
/// # 契約
/// - 拒む: 流れでなければ `End`
/// - 後: 位置は `reader` の読み終えた所 @test(sake::guests wicframe::the_default_host_matches_windows)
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
pub fn spot(ole32: &Ole32, api: &'static str, stream: u32) -> Result<Spot<u32>, End> {
    Ok(found(ole32, api, stream)?.0.at)
}

/// 流れ `stream` のブロックの手。
///
/// # 契約
/// - 拒む: 流れでなければ `End`
/// - 後: 今のブロックの手 @test(sake::guests olestream::the_default_host_matches_windows)
pub(crate) fn memory(ole32: &Ole32, api: &'static str, stream: u32) -> Result<u32, End> {
    Ok(found(ole32, api, stream)?.1.memory)
}

/// ブロック `memory` の上の流れを、区画 `stream` に作る。
///
/// # 契約
/// - 前: `stream` は作ったばかりの IStream の区画 @caller
/// - 拒む: [`needs::contents`] の拒む手は `End`。中身の番号が尽きれば `Limit`
/// - 後: 参照 1・位置 0 で、大きさが今の GlobalSize の流れ @test(sake::guests olestream::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — kernel32 の文脈を借りるだけで、流れの表は変えない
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
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, u32, Shared, u32) -> Result<Shared, End>)]
fn resized(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, number: u32, shared: Shared, size: u32) -> Result<Shared, End> {
    let memory = needs::resize_block(ctx, api, shared.memory, block_bytes(size))?;
    let shared = Shared { memory, size, ..shared };
    ctx.dll_mut().streams.shared.counted_put(number, shared)?;
    Ok(shared)
}
