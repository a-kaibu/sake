//! HGLOBAL の上の流れ (ole32 の `CreateStreamOnHGlobal`・`GetHGlobalFromStream` と IStream)。
//!
//! Windows 実機 (guest/olepicture.golden・guest/olestream.golden) で測った。流れの中身と位置の決まりは [`super::flow`]。
//! - CreateStreamOnHGlobal: S_OK で最後のエラーを 0 にする。流れの参照は 1。NULL の HGLOBAL なら空の動かせるブロックを作る。
//!   HGLOBAL の鍵の数は変えない。
//! - IUnknown・ISequentialStream・IStream の面は同じポインタ。
//! - 最後の流れが消えると、fDeleteOnRelease なら HGLOBAL を解放し、最後のエラーを (解放しなくても) 0 にする。
//! - Commit と Revert は何もしないで S_OK、LockRegion と UnlockRegion は STG_E_INVALIDFUNCTION。
//! - Stat は種類 (STGTY_STREAM) と大きさの他は全て 0 で、旗は見ない (名前は NULL)。

use crate::win::args::{Bool32, ComObject, DataLength, Flags, Hglobal, Offset, SeekOrigin};
use crate::win::cases::Ole32Case;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::error::WinError;
use crate::win::ole32::com::{IID_IUNKNOWN, Interface, S_OK, Slot, com_out, guid};
use crate::win::Reply;
use crate::win::ctx::Ctx;
use crate::win::ole32::Ole32;
use crate::end::End;
use crate::guest::{Va, host_len, len32};

use super::{flow, needs};

/// 流れの関数。
pub static APIS: [Api; 2] = [
    api!(Ole32, "CreateStreamOnHGlobal", typed create_stream_on_hglobal),
    api!(Ole32, "GetHGlobalFromStream", typed get_hglobal_from_stream),
];

/// IStream (objidl.h の宣言の順)。
pub static ISTREAM: Interface = Interface {
    module: crate::win::api::Dll::Ole32,
    name: "IStream",
    slots: &[
        Slot::Api(api!(Ole32, "IStream::QueryInterface", typed query_interface)),
        Slot::Api(api!(Ole32, "IStream::AddRef", typed add_ref)),
        Slot::Api(api!(Ole32, "IStream::Release", typed stream_release)),
        Slot::Api(api!(Ole32, "IStream::Read", typed read)),
        Slot::Api(api!(Ole32, "IStream::Write", typed write)),
        Slot::Api(api!(Ole32, "IStream::Seek", typed seek)),
        Slot::Api(api!(Ole32, "IStream::SetSize", typed set_size)),
        Slot::Api(api!(Ole32, "IStream::CopyTo", typed copy_to)),
        Slot::Api(api!(Ole32, "IStream::Commit", typed commit)),
        Slot::Api(api!(Ole32, "IStream::Revert", typed revert)),
        Slot::Api(api!(Ole32, "IStream::LockRegion", typed lock_region)),
        Slot::Api(api!(Ole32, "IStream::UnlockRegion", typed unlock_region)),
        Slot::Api(api!(Ole32, "IStream::Stat", typed stat)),
        Slot::Api(api!(Ole32, "IStream::Clone", typed stream_clone)),
    ],
};

/// E_INVALIDARG
const E_INVALIDARG: u32 = 0x8007_0057;
/// E_NOINTERFACE
const E_NOINTERFACE: u32 = 0x8000_4002;
/// STG_E_INVALIDFUNCTION
const STG_E_INVALIDFUNCTION: u32 = 0x8003_0001;
/// STG_E_SEEKERROR
const STG_E_SEEKERROR: u32 = 0x8003_0019;
/// STATSTG の種類 STGTY_STREAM
const STGTY_STREAM: u32 = 2;
/// STATSTG の大きさ (32 ビット)。
const STATSTG: usize = 72;

/// IID_IStream
pub(in crate::win) const IID_ISTREAM: [u8; 16] = guid(0x0000_000C, 0x0000, 0x0000, [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46]);
/// IID_ISequentialStream
pub(in crate::win) const IID_ISEQUENTIAL_STREAM: [u8; 16] = guid(0x0C73_3A30, 0x2A1C, 0x11CE, [0xAD, 0xE5, 0x00, 0xAA, 0x00, 0x44, 0x77, 0x3D]);
/// IID_IMarshal
const IID_IMARSHAL: [u8; 16] = guid(0x0000_0003, 0x0000, 0x0000, [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46]);
/// IID_IAgileObject
const IID_IAGILE: [u8; 16] = guid(0x94EA_2B94, 0xE9CC, 0x49E0, [0xC0, 0xFF, 0xEE, 0x64, 0xCA, 0x8F, 0x5B, 0x90]);
/// IID_IPersist
const IID_IPERSIST: [u8; 16] = guid(0x0000_010C, 0x0000, 0x0000, [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46]);
/// IID_IPersistStream
const IID_IPERSIST_STREAM: [u8; 16] = guid(0x0000_0109, 0x0000, 0x0000, [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46]);
/// IID_IStorage
const IID_ISTORAGE: [u8; 16] = guid(0x0000_000B, 0x0000, 0x0000, [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46]);
/// IID_ILockBytes
const IID_ILOCK_BYTES: [u8; 16] = guid(0x0000_000A, 0x0000, 0x0000, [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46]);
/// IID_IDispatch
const IID_IDISPATCH: [u8; 16] = guid(0x0002_0400, 0x0000, 0x0000, [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46]);
/// IID_IWICStream
const IID_WIC_STREAM: [u8; 16] = guid(0x135F_F860, 0x22B7, 0x4DDF, [0xB0, 0xF6, 0x21, 0x8F, 0x4F, 0x29, 0x9A, 0x43]);
/// IID_IWICImagingFactory
const IID_WIC_FACTORY: [u8; 16] = guid(0xEC5E_C8A9, 0xC395, 0x4314, [0x9C, 0x77, 0x54, 0xD7, 0xA9, 0x35, 0xFF, 0x70]);
/// IID_IWICBitmapSource
const IID_WIC_SOURCE: [u8; 16] = guid(0x0000_0120, 0xA8F2, 0x4877, [0xBA, 0x0A, 0xFD, 0x2B, 0x66, 0x45, 0xFB, 0x94]);

/// 流れが IID `iid` の面を持つか。
///
/// # 契約
/// - 拒む: 測っていない IID は `UnmeasuredStreamInterface`
/// - 後: IUnknown・ISequentialStream・IStream なら真。答えないと測った IID なら偽 @test(sake::guests olestream::the_default_host_matches_windows)
///
/// 篩型で絞らない: IID はどのバイト列でも (比べるだけ)
const fn answers(iid: [u8; 16]) -> Result<bool, Ole32Case> {
    match iid {
        IID_IUNKNOWN | IID_ISEQUENTIAL_STREAM | IID_ISTREAM => Ok(true),
        IID_IMARSHAL | IID_IAGILE | IID_IPERSIST | IID_IPERSIST_STREAM | IID_ISTORAGE | IID_ILOCK_BYTES | IID_IDISPATCH
        | IID_WIC_STREAM | IID_WIC_FACTORY | IID_WIC_SOURCE => Ok(false),
        _ => Err(Ole32Case::UnmeasuredStreamInterface),
    }
}

/// 要る番地 `pointer` が NULL のときの答え。
///
/// # 契約
/// - 拒む: NULL でなければ `None` (断らない)
/// - 後: NULL なら E_INVALIDARG @kani(ole_stream_answers) @test(sake::guests olestream::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
pub(super) const fn refused(pointer: u32) -> Option<u32> {
    if pointer == 0 { Some(E_INVALIDARG) } else { None }
}

/// 流れの状態に触れない方法。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Still {
    /// Commit
    Commit,
    /// Revert
    Revert,
    /// LockRegion
    LockRegion,
    /// UnlockRegion
    UnlockRegion,
}

/// 流れの状態に触れない方法 `method` の答え。
///
/// # 契約
/// - 後: Commit と Revert は S_OK、LockRegion と UnlockRegion は STG_E_INVALIDFUNCTION @kani(ole_stream_answers) @test(sake::guests olestream::the_default_host_matches_windows)
///
/// 篩型で絞らない: 列挙はどの値でも (表を引くだけ)
pub(super) const fn still(method: Still) -> u32 {
    match method {
        Still::Commit | Still::Revert => S_OK,
        Still::LockRegion | Still::UnlockRegion => STG_E_INVALIDFUNCTION,
    }
}

/// 出力先 `out` が NULL でなければ `bytes` を書く。
///
/// # 契約
/// - 拒む: NULL でない書けない出力先なら `End` (Windows で測っていない)
/// - 後: NULL なら何もしない。他は `bytes` を書いた @test(sake::guests olestream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, u32, &[u8]) -> Result<(), End>)]
fn tell(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, out: u32, bytes: &[u8]) -> Result<(), End> {
    if out == 0 { Ok(()) } else { com_out(ctx.process(), ctx.env(), api, out, bytes) }
}

/// # 契約
/// - 拒む: Global のブロックでない手、書けない出力先なら `End` (Windows で測っていない)。区画が尽きれば `Limit`
/// - 後: 出力先が NULL なら E_INVALIDARG。他は参照 1 の流れを作って出力先へ書き、最後のエラーを 0 にして S_OK。HGLOBAL が NULL なら、空の動かせるブロックを作る @test(sake::guests olepicture::the_default_host_matches_windows) @test(sake::guests olestream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 流れを作った後で書けずに止まる (流れは残る)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (Hglobal, Bool32, Va)) -> Result<Reply, End>)]
fn create_stream_on_hglobal(ctx: &mut Ctx<'_, '_, Ole32>, (memory, delete, out): (Hglobal, Bool32, Va)) -> Result<Reply, End> {
    const API: &str = "CreateStreamOnHGlobal";
    if let Some(answer) = refused(out.get()) {
        return Ok(Reply::Return(answer));
    }
    let memory = if memory.0 == 0 { needs::empty_block(ctx, API)? } else { memory.0 };
    needs::contents(ctx, API, memory)?;
    let stream = ctx.com_object(&ISTREAM)?;
    flow::open(ctx, API, stream, memory, delete.0 != 0)?;
    com_out(ctx.process(), ctx.env(), API, out.get(), &stream.to_le_bytes())?;
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(S_OK))
}

/// # 契約
/// - 拒む: ole32 の流れでない、書けない出力先なら `End` (Windows で測っていない)
/// - 後: 流れか出力先が NULL なら E_INVALIDARG。他は流れの今の HGLOBAL を出力先へ書いて S_OK。最後のエラーは変えない @test(sake::guests olestream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (Va, Va)) -> Result<Reply, End>)]
fn get_hglobal_from_stream(ctx: &mut Ctx<'_, '_, Ole32>, (stream, out): (Va, Va)) -> Result<Reply, End> {
    const API: &str = "GetHGlobalFromStream";
    if let Some(answer) = refused(stream.get()).or(refused(out.get())) {
        return Ok(Reply::Return(answer));
    }
    let memory = flow::memory(ctx.dll(), API, stream.get())?;
    com_out(ctx.process(), ctx.env(), API, out.get(), &memory.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// # 契約
/// - 拒む: 流れでない、読めない IID、測っていない IID、書けない出力先なら `End`
/// - 後: 出力先が NULL なら E_INVALIDARG。持つ面なら参照を一つ増やして同じ番地を書き S_OK、持たない面なら NULL を書いて E_NOINTERFACE。最後のエラーは変えない @test(sake::guests olestream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject, Va, Va)) -> Result<Reply, End>)]
fn query_interface(ctx: &mut Ctx<'_, '_, Ole32>, (this, iid, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IStream::QueryInterface";
    flow::length(ctx.dll(), API, this.0)?;
    if let Some(answer) = refused(out.get()) {
        return Ok(Reply::Return(answer));
    }
    let mut guid = [0u8; 16];
    if abi::read_into(ctx.process(), ctx.env(), iid, &mut guid).or_fault()?.is_err() {
        return Err(unsupported(API, Ole32Case::UnreadableGuid));
    }
    if answers(guid).map_err(|case| unsupported(API, case))? {
        flow::retain(ctx, API, this.0)?;
        com_out(ctx.process(), ctx.env(), API, out.get(), &this.0.to_le_bytes())?;
        Ok(Reply::Return(S_OK))
    } else {
        com_out(ctx.process(), ctx.env(), API, out.get(), &0u32.to_le_bytes())?;
        Ok(Reply::Return(E_NOINTERFACE))
    }
}

/// # 契約
/// - 拒む: 流れでなければ `End`。数があふれれば `Limit`
/// - 後: 参照を一つ増やした後の数。最後のエラーは変えない @test(sake::guests olestream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 流れの表を借りるだけで、数は増やさずに止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject,)) -> Result<Reply, End>)]
fn add_ref(ctx: &mut Ctx<'_, '_, Ole32>, (this,): (ComObject,)) -> Result<Reply, End> {
    let refs = flow::retain(ctx, "IStream::AddRef", this.0)?;
    Ok(Reply::Return(refs))
}

/// # 契約
/// - 拒む: 流れでなければ `End`
/// - 後: 参照を一つ減らして残りの数を返す。0 になれば流れを消し ([`flow::release`])、分け合う流れが残っていなければ最後のエラーを 0 にする @test(sake::guests olepicture::the_default_host_matches_windows) @test(sake::guests olestream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 外した後で解放か最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject,)) -> Result<Reply, End>)]
fn stream_release(ctx: &mut Ctx<'_, '_, Ole32>, (this,): (ComObject,)) -> Result<Reply, End> {
    flow::release(ctx, "IStream::Release", this.0).map(Reply::Return)
}

/// # 契約
/// - 拒む: 流れでない、書けない出力先なら `End` (Windows で測っていない)
/// - 後: 位置から終わりまでの `count` バイトまでを写して S_OK。読んだ数を (出力先が NULL でなければ) 書く。終わりから先なら 0 バイト @test(sake::guests olestream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 位置を進めた後で書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject, Va, DataLength, Va)) -> Result<Reply, End>)]
fn read(ctx: &mut Ctx<'_, '_, Ole32>, (this, buffer, count, done): (ComObject, Va, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "IStream::Read";
    let bytes = flow::read(ctx, API, this.0, count.0)?;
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 伸ばした後で写す途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject, Va, DataLength, Va)) -> Result<Reply, End>)]
fn write(ctx: &mut Ctx<'_, '_, Ole32>, (this, buffer, count, done): (ComObject, Va, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "IStream::Write";
    let room = flow::room(ctx, API, this.0, count.0)?;
    let mut bytes = vec![0; host_len(count.0)];
    if count.0 != 0 && abi::read_into(ctx.process(), ctx.env(), buffer, &mut bytes).or_fault()?.is_err() {
        return Err(unsupported(API, Ole32Case::UnreadableBytes));
    }
    flow::fill(ctx, room, &bytes)?;
    tell(ctx, API, done.get(), &count.0.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// # 契約
/// - 拒む: 流れでない、書けない出力先なら `End` (Windows で測っていない)
/// - 後: [`flow::sought`] の位置へ動かして S_OK、動けなければ STG_E_SEEKERROR。どちらも今の位置を (出力先が NULL でなければ) 64 ビットで書く。最後のエラーは変えない @test(sake::guests olestream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 動かした後で書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject, Offset, Offset, SeekOrigin, Va)) -> Result<Reply, End>)]
fn seek(ctx: &mut Ctx<'_, '_, Ole32>, (this, low, _high, origin, out): (ComObject, Offset, Offset, SeekOrigin, Va)) -> Result<Reply, End> {
    const API: &str = "IStream::Seek";
    let moved = flow::seek(ctx, API, this.0, low.0, origin.0)?;
    let (at, _) = flow::place(ctx.dll(), API, this.0)?;
    tell(ctx, API, out.get(), &u64::from(at).to_le_bytes())?;
    Ok(Reply::Return(if moved.is_some() { S_OK } else { STG_E_SEEKERROR }))
}

/// # 契約
/// - 拒む: 流れでない、伸ばせないブロックなら `End` (Windows で測っていない)
/// - 後: 大きさを `low` (上の語は見ない) にして S_OK。伸びた所は 0。位置と最後のエラーは変えない @test(sake::guests olestream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを伸縮する途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject, Offset, Offset)) -> Result<Reply, End>)]
fn set_size(ctx: &mut Ctx<'_, '_, Ole32>, (this, low, _high): (ComObject, Offset, Offset)) -> Result<Reply, End> {
    flow::resize(ctx, "IStream::SetSize", this.0, low.0)?;
    Ok(Reply::Return(S_OK))
}

/// # 契約
/// - 拒む: どちらかが ole32 の流れでない、書けない出力先、伸ばせないブロックなら `End` (Windows で測っていない)
/// - 後: 位置が終わりより先なら STG_E_SEEKERROR で 0 バイト。他は終わりまでの `count` (64 ビット) バイトまでを `to` の位置へ書き、元の位置をその分だけ進めて S_OK。同じ流れへの写しは、書いて進んだ位置をさらに進める。読んだ数と書いた数を (出力先が NULL でなければ) 64 ビットで書く @test(sake::guests olestream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写した後で数を書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject, Va, Offset, Offset, Va, Va)) -> Result<Reply, End>)]
fn copy_to(ctx: &mut Ctx<'_, '_, Ole32>, (this, to, low, high, got, put): (ComObject, Va, Offset, Offset, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IStream::CopyTo";
    let count = if high.0 == 0 { low.0 } else { u32::MAX };
    let copied = flow::copy(ctx, API, this.0, to.get(), count)?;
    let len = len32(copied.unwrap_or(0)).ok_or(unsupported(API, Ole32Case::StreamOver4GiB))?;
    let done = u64::from(len).to_le_bytes();
    tell(ctx, API, got.get(), &done)?;
    tell(ctx, API, put.get(), &done)?;
    Ok(Reply::Return(if copied.is_some() { S_OK } else { STG_E_SEEKERROR }))
}

/// # 契約
/// - 拒む: 流れでなければ `End`
/// - 後: 旗によらず S_OK。何も変えない @test(sake::guests olestream::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject, Flags)) -> Result<Reply, End>)]
fn commit(ctx: &mut Ctx<'_, '_, Ole32>, (this, _flags): (ComObject, Flags)) -> Result<Reply, End> {
    flow::length(ctx.dll(), "IStream::Commit", this.0)?;
    Ok(Reply::Return(still(Still::Commit)))
}

/// # 契約
/// - 拒む: 流れでなければ `End`
/// - 後: S_OK。何も変えない @test(sake::guests olestream::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject,)) -> Result<Reply, End>)]
fn revert(ctx: &mut Ctx<'_, '_, Ole32>, (this,): (ComObject,)) -> Result<Reply, End> {
    flow::length(ctx.dll(), "IStream::Revert", this.0)?;
    Ok(Reply::Return(still(Still::Revert)))
}

/// # 契約
/// - 拒む: 流れでなければ `End`
/// - 後: 引数によらず STG_E_INVALIDFUNCTION。何も変えない @test(sake::guests olestream::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject, Offset, Offset, Offset, Offset, Flags)) -> Result<Reply, End>)]
fn lock_region(ctx: &mut Ctx<'_, '_, Ole32>, (this, ..): (ComObject, Offset, Offset, Offset, Offset, Flags)) -> Result<Reply, End> {
    flow::length(ctx.dll(), "IStream::LockRegion", this.0)?;
    Ok(Reply::Return(still(Still::LockRegion)))
}

/// # 契約
/// - 拒む: 流れでなければ `End`
/// - 後: 引数によらず STG_E_INVALIDFUNCTION。何も変えない @test(sake::guests olestream::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject, Offset, Offset, Offset, Offset, Flags)) -> Result<Reply, End>)]
fn unlock_region(ctx: &mut Ctx<'_, '_, Ole32>, (this, ..): (ComObject, Offset, Offset, Offset, Offset, Flags)) -> Result<Reply, End> {
    flow::length(ctx.dll(), "IStream::UnlockRegion", this.0)?;
    Ok(Reply::Return(still(Still::UnlockRegion)))
}

/// 大きさ `size` の流れの STATSTG。
///
/// # 契約
/// - 後: 種類が STGTY_STREAM、大きさが `size`、名前・時刻・旗・CLSID は全て 0 @kani(ole_stream_status) @test(sake::guests olestream::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (並べるだけ)
pub(in crate::win) const fn status(size: u32) -> [u8; STATSTG] {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject, Va, Flags)) -> Result<Reply, End>)]
fn stat(ctx: &mut Ctx<'_, '_, Ole32>, (this, out, _flags): (ComObject, Va, Flags)) -> Result<Reply, End> {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 流れを作った後で書けずに止まる (流れは残る)
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject, Va)) -> Result<Reply, End>)]
fn stream_clone(ctx: &mut Ctx<'_, '_, Ole32>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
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
