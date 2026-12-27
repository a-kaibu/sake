//! IStream の読み書き・位置・大きさ・状態。

use sake_num::{Absent, OrAbsent as _};
use sake::win::args::{ComObject, DataLength, Flags, Offset, SeekOrigin};
use sake::win::cases::Ole32Case;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use sake::win::ole32::com::{S_OK, com_out};
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake::win::ole32::Ole32;
use sake::end::End;
use sake::guest::{Va, host_len, len32};
use crate::flow;
use super::{ISTREAM, STATSTG, STGTY_STREAM, STG_E_SEEKERROR, Still, refused, still, tell};

/// # 契約
/// - 拒む: 流れでない、書けない出力先なら `End` (Windows で測っていない)
/// - 後: 位置から終わりまでの `count` バイトまでを写して S_OK。読んだ数を (出力先が NULL でなければ) 書く。終わりから先なら 0 バイト @test(sake::guests olestream::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject, Va, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn read(ctx: &mut Ctx<'_, '_, Ole32>, (this, buffer, count, done): (ComObject, Va, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "IStream::Read";
    let bytes = flow::read(ctx, API, this, count.0)?;
    if !bytes.is_empty() {
        com_out(ctx.process(), ctx.env(), API, buffer.get(), &bytes)?;
    }
    let len = len32(bytes.len()).ok_or(unsupported(API, Ole32Case::StreamOver4GiB))?;
    tell(ctx, API, done.get(), &len.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// # 契約
/// - 拒む: 流れでない、読めない入れ物、書けない出力先、伸ばせないブロックなら `End` (Windows で測っていない)
/// - 後: 位置へ `count` バイトを書いて S_OK。終わりを越えれば伸ばす。書いた数を (出力先が NULL でなければ) 書く @test(sake::guests olestream::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject, Va, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn write(ctx: &mut Ctx<'_, '_, Ole32>, (this, buffer, count, done): (ComObject, Va, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "IStream::Write";
    let room = flow::room(ctx, API, this.0, count.0)?;
    let bytes = if count.0 == 0 { Vec::new() } else { abi::read_vec(ctx.process(), ctx.env(), buffer, host_len(count.0)).or_unsupported(API, Ole32Case::UnreadableBytes)? };
    flow::fill(ctx, room, &bytes)?;
    tell(ctx, API, done.get(), &count.0.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// # 契約
/// - 拒む: 流れでない、書けない出力先なら `End` (Windows で測っていない)
/// - 後: [`flow::sought`] の位置へ動かして S_OK、動けなければ STG_E_SEEKERROR。どちらも今の位置を (出力先が NULL でなければ) 64 ビットで書く。最後のエラーは変えない @test(sake::guests olestream::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject, Offset, Offset, SeekOrigin, Va)) -> Result<Reply, End>)]
pub(super) fn seek(ctx: &mut Ctx<'_, '_, Ole32>, (this, low, _high, origin, out): (ComObject, Offset, Offset, SeekOrigin, Va)) -> Result<Reply, End> {
    const API: &str = "IStream::Seek";
    let moved = flow::seek(ctx, API, this, flow::Seek { by: low.0, origin: origin.0 })?;
    let (at, _) = flow::place(ctx.dll(), API, this.0)?;
    tell(ctx, API, out.get(), &u64::from(at).to_le_bytes())?;
    Ok(Reply::Return(if moved.is_some() { S_OK } else { STG_E_SEEKERROR }))
}

/// # 契約
/// - 拒む: 流れでない、伸ばせないブロックなら `End` (Windows で測っていない)
/// - 後: 大きさを `low` (上の語は見ない) にして S_OK。伸びた所は 0。位置と最後のエラーは変えない @test(sake::guests olestream::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject, Offset, Offset)) -> Result<Reply, End>)]
pub(super) fn set_size(ctx: &mut Ctx<'_, '_, Ole32>, (this, low, _high): (ComObject, Offset, Offset)) -> Result<Reply, End> {
    flow::resize(ctx, "IStream::SetSize", this.0, low.0)?;
    Ok(Reply::Return(S_OK))
}

/// # 契約
/// - 拒む: どちらかが ole32 の流れでない、書けない出力先、伸ばせないブロックなら `End` (Windows で測っていない)
/// - 後: 位置が終わりより先なら STG_E_SEEKERROR で 0 バイト。他は終わりまでの `count` (64 ビット) バイトまでを `to` の位置へ書き、元の位置をその分だけ進めて S_OK。同じ流れへの写しは、書いて進んだ位置をさらに進める。読んだ数と書いた数を (出力先が NULL でなければ) 64 ビットで書く @test(sake::guests olestream::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject, Va, Offset, Offset, Va, Va)) -> Result<Reply, End>)]
pub(super) fn copy_to(ctx: &mut Ctx<'_, '_, Ole32>, (this, to, low, high, got, put): (ComObject, Va, Offset, Offset, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IStream::CopyTo";
    let count = if high.0 == 0 { low.0 } else { u32::MAX };
    let copied = flow::copy(ctx, API, this.0, to.get(), count)?;
    let len = len32(copied.absent(Absent::Omitted, 0)).ok_or(unsupported(API, Ole32Case::StreamOver4GiB))?;
    let done = u64::from(len).to_le_bytes();
    tell(ctx, API, got.get(), &done)?;
    tell(ctx, API, put.get(), &done)?;
    Ok(Reply::Return(if copied.is_some() { S_OK } else { STG_E_SEEKERROR }))
}

/// # 契約
/// - 拒む: 流れでなければ `End`
/// - 後: 旗によらず S_OK。何も変えない @test(sake::guests olestream::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject, Flags)) -> Result<Reply, End>)]
pub(super) fn commit(ctx: &mut Ctx<'_, '_, Ole32>, (this, _flags): (ComObject, Flags)) -> Result<Reply, End> {
    flow::length(ctx.dll(), "IStream::Commit", this.0)?;
    Ok(Reply::Return(still(Still::Commit)))
}

/// # 契約
/// - 拒む: 流れでなければ `End`
/// - 後: S_OK。何も変えない @test(sake::guests olestream::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn revert(ctx: &mut Ctx<'_, '_, Ole32>, (this,): (ComObject,)) -> Result<Reply, End> {
    flow::length(ctx.dll(), "IStream::Revert", this.0)?;
    Ok(Reply::Return(still(Still::Revert)))
}

/// # 契約
/// - 拒む: 流れでなければ `End`
/// - 後: 引数によらず STG_E_INVALIDFUNCTION。何も変えない @test(sake::guests olestream::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject, Offset, Offset, Offset, Offset, Flags)) -> Result<Reply, End>)]
pub(super) fn lock_region(ctx: &mut Ctx<'_, '_, Ole32>, (this, ..): (ComObject, Offset, Offset, Offset, Offset, Flags)) -> Result<Reply, End> {
    flow::length(ctx.dll(), "IStream::LockRegion", this.0)?;
    Ok(Reply::Return(still(Still::LockRegion)))
}

/// # 契約
/// - 拒む: 流れでなければ `End`
/// - 後: 引数によらず STG_E_INVALIDFUNCTION。何も変えない @test(sake::guests olestream::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject, Offset, Offset, Offset, Offset, Flags)) -> Result<Reply, End>)]
pub(super) fn unlock_region(ctx: &mut Ctx<'_, '_, Ole32>, (this, ..): (ComObject, Offset, Offset, Offset, Offset, Flags)) -> Result<Reply, End> {
    flow::length(ctx.dll(), "IStream::UnlockRegion", this.0)?;
    Ok(Reply::Return(still(Still::UnlockRegion)))
}

/// 大きさ `size` の流れの STATSTG。
///
/// # 契約
/// - 後: 種類が STGTY_STREAM、大きさが `size`、名前・時刻・旗・CLSID は全て 0 @kani(ole_stream_status) @test(sake::guests olestream::the_default_host_matches_windows)
#[must_use]
pub const fn status(size: u32) -> [u8; STATSTG] {
    let [k0, k1, k2, k3] = STGTY_STREAM.to_le_bytes();
    let [s0, s1, s2, s3] = size.to_le_bytes();
    let mut out = [0; STATSTG];
    let [_, _, _, _, a0, a1, a2, a3, b0, b1, b2, b3, ..] = &mut out;
    (*a0, *a1, *a2, *a3) = (k0, k1, k2, k3);
    (*b0, *b1, *b2, *b3) = (s0, s1, s2, s3);
    out
}

/// # 契約
/// - 拒む: 流れでない、書けない出力先なら `End` (Windows で測っていない)
/// - 後: 出力先が NULL なら E_INVALIDARG。他は旗によらず [`status`] を書いて S_OK。最後のエラーは変えない @test(sake::guests olestream::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject, Va, Flags)) -> Result<Reply, End>)]
pub(super) fn stat(ctx: &mut Ctx<'_, '_, Ole32>, (this, out, _flags): (ComObject, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "IStream::Stat";
    let size = flow::length(ctx.dll(), API, this.0)?;
    if let Some(answer) = refused(out.get()) {
        return Ok(Reply::Return(answer));
    }
    com_out(ctx.process(), ctx.env(), API, out.get(), &status(size))?;
    Ok(Reply::Return(S_OK))
}

/// # 契約
/// - 拒む: 流れでない、書けない出力先なら `End` (Windows で測っていない)。区画が尽きれば `Limit`
/// - 後: 出力先が NULL なら E_INVALIDARG。他は中身を分け合い同じ位置から始まる参照 1 の流れを書いて S_OK。最後のエラーは変えない @test(sake::guests olestream::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 流れを作った後で書けずに止まる (流れは残る)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn stream_clone(ctx: &mut Ctx<'_, '_, Ole32>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IStream::Clone";
    flow::place(ctx.dll(), API, this.0)?;
    if let Some(answer) = refused(out.get()) {
        return Ok(Reply::Return(answer));
    }
    let twin = ctx.com_object(&ISTREAM)?;
    flow::split(ctx, API, this.0, twin)?;
    com_out(ctx.process(), ctx.env(), API, out.get(), &twin.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}
