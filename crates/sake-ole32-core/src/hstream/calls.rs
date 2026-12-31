//! その場で済む方法 (QueryInterface・AddRef・Seek・Commit・Revert・Lock・Unlock・Stat と GetHGlobalFromStream)。

use sake_winapi::args::{ComObject, Flags, SeekOrigin};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::{LargeInteger, StatStgAt, WordOut};
use sake_winapi::step::{Answer, Halt, refuse_fault};

use super::table::Streams;
use super::{E_INVALIDARG, STG_E_INVALIDFUNCTION, STG_E_SEEKERROR};
use crate::cases::Ole32Case;
use crate::flow::Spot;
use crate::guid::calls::S_OK;
use sake_num::guid;
use crate::place::{Origin, Place};
use crate::stat::status_words;

/// E_NOINTERFACE
const E_NOINTERFACE: u32 = 0x8000_4002;
/// IID_IUnknown
const IID_IUNKNOWN: [u8; 16] = guid(0x00000000_0000_0000_C000_000000000046);
/// IID_IStream
pub const IID_ISTREAM: [u8; 16] = guid(0x0000000C_0000_0000_C000_000000000046);
/// IID_ISequentialStream
pub const IID_ISEQUENTIAL_STREAM: [u8; 16] = guid(0x0C733A30_2A1C_11CE_ADE5_00AA0044773D);
/// 面が無いと測った IID: IMarshal・IAgileObject・IPersist・IPersistStream・IStorage・ILockBytes・IDispatch・IWICStream・
/// IWICImagingFactory・IWICBitmapSource。
const ABSENT: [[u8; 16]; 10] = [
    guid(0x00000003_0000_0000_C000_000000000046),
    guid(0x94EA2B94_E9CC_49E0_C0FF_EE64CA8F5B90),
    guid(0x0000010C_0000_0000_C000_000000000046),
    guid(0x00000109_0000_0000_C000_000000000046),
    guid(0x0000000B_0000_0000_C000_000000000046),
    guid(0x0000000A_0000_0000_C000_000000000046),
    guid(0x00020400_0000_0000_C000_000000000046),
    guid(0x135FF860_22B7_4DDF_B0F6_218F4F299A43),
    guid(0xEC5EC8A9_C395_4314_9C77_54D7A935FF70),
    guid(0x00000120_A8F2_4877_BA0A_FD2B6645FB94),
];

/// 流れの関数が借りるもの。
pub struct HStreams<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// 作った流れの全て。
    pub streams: &'a mut Streams,
}

/// 流れが IID `iid` の面を持つか。
///
/// # 契約
/// - 拒む: 測っていない IID は `UnmeasuredStreamInterface`
/// - 後: IUnknown・ISequentialStream・IStream なら真。答えないと測った IID なら偽 @test(only_the_stream_faces_answer) @test(sake::guests olestream::the_default_host_matches_windows)
fn answers(iid: [u8; 16]) -> Result<bool, Ole32Case> {
    match iid {
        IID_IUNKNOWN | IID_ISEQUENTIAL_STREAM | IID_ISTREAM => Ok(true),
        other if ABSENT.contains(&other) => Ok(false),
        _ => Err(Ole32Case::UnmeasuredStreamInterface),
    }
}

/// 流れの位置を変える要求。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seek {
    /// 移動量の下の語。
    pub by: u32,
    /// 起点の番号 (0 は始まり、1 は今の位置、2 は終わり)。
    pub origin: u32,
}

/// 流れ `stream` の位置を変える。動けなければ位置はそのままで `None`。
///
/// # Errors
///
/// 流れでなければ拒む。
///
/// # 契約
/// - 後: [`Place::moved`] の位置へ動かして `Some` @test(a_seek_stays_or_moves)
pub fn seek_stream(streams: &mut Streams, stream: u32, Seek { by, origin }: Seek) -> Result<Option<u32>, Halt> {
    let (view, shared) = streams.found(stream)?;
    let origin = Origin(origin);
    let at = if origin.from_here() { view.at()? } else { 0 };
    let to = Place { at, size: shared.size }.moved(origin, by.cast_signed());
    if let Some(at) = to {
        streams.move_to(stream, Spot::At(at))?;
    }
    Ok(to)
}

/// `GetHGlobalFromStream(pstm, phglobal)`。最後のエラーは変えない。
///
/// # Errors
///
/// ole32 の流れでない、書けない出力先は扱わない。
///
/// # 契約
/// - 後: 流れか出力先が NULL なら E_INVALIDARG。他は流れの今の HGLOBAL を出力先へ書いて S_OK @test(sake::guests olestream::the_default_host_matches_windows)
pub fn get_hglobal_from_stream(mut view: HStreams<'_>, (stream, out): (Va, WordOut)) -> Result<Answer, Halt> {
    if stream.get() == 0 || out.at().get() == 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    let (_, shared) = view.streams.found(stream.get())?;
    refuse_fault(view.guest.write(out.at(), &out.encoded(shared.memory)), Ole32Case::UnwritableOut)?;
    Ok(Answer::new(S_OK))
}

/// `IStream::QueryInterface(this, riid, ppv)`。最後のエラーは変えない。
///
/// # Errors
///
/// 流れでない、読めない IID、測っていない IID、書けない出力先は扱わない。
///
/// # 契約
/// - 後: 出力先が NULL なら E_INVALIDARG。持つ面なら参照を一つ増やして同じ番地を書き S_OK、持たない面なら NULL を書いて E_NOINTERFACE @test(sake::guests olestream::the_default_host_matches_windows)
pub fn query_interface(mut view: HStreams<'_>, (this, iid, out): (ComObject, Va, WordOut)) -> Result<Answer, Halt> {
    view.streams.found(this.0)?;
    if out.at().get() == 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    let wanted = refuse_fault(view.guest.read::<16>(iid), Ole32Case::UnreadableGuid)?;
    let (found, answer) = if answers(wanted).map_err(|case| Halt::Refused(case.into()))? {
        view.streams.retain(this.0)?;
        (this.0, S_OK)
    } else {
        (0, E_NOINTERFACE)
    };
    refuse_fault(view.guest.write(out.at(), &out.encoded(found)), Ole32Case::UnwritableOut)?;
    Ok(Answer::new(answer))
}

/// `IStream::AddRef(this)`。
///
/// # Errors
///
/// 流れでなければ拒む。数があふれれば上限。
///
/// # 契約
/// - 後: 参照を一つ増やした後の数。最後のエラーは変えない @test(sake::guests olestream::the_default_host_matches_windows)
pub fn add_ref(view: HStreams<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    view.streams.retain(this.0).map(Answer::new)
}

/// `IStream::Seek(this, dlibMove, dwOrigin, plibNewPosition)`。移動の上の 32 ビットは見ない。
///
/// # Errors
///
/// 流れでない、書けない出力先は扱わない。
///
/// # 契約
/// - 後: 動けば S_OK、動けなければ STG_E_SEEKERROR。どちらも今の位置を (出力先が NULL でなければ) 64 ビットで書く @test(sake::guests olestream::the_default_host_matches_windows)
pub fn seek(mut view: HStreams<'_>, (this, by, origin, out): (ComObject, LargeInteger, SeekOrigin, Va)) -> Result<Answer, Halt> {
    let moved = seek_stream(view.streams, this.0, Seek { by: sake_num::low_word(by.0), origin: origin.0 })?;
    let at = view.streams.found(this.0)?.0.at()?;
    refuse_fault(view.guest.write_optional_words(out, &[at, 0]), Ole32Case::UnwritableOut)?;
    Ok(Answer::new(if moved.is_some() { S_OK } else { STG_E_SEEKERROR }))
}

/// 流れ `this` を確かめて、決まった答え `answer` を返す。
fn still(view: &HStreams<'_>, this: ComObject, answer: u32) -> Result<Answer, Halt> {
    view.streams.found(this.0)?;
    Ok(Answer::new(answer))
}

/// `IStream::Commit(this, grfCommitFlags)`。旗は見ない。
///
/// # Errors
///
/// 流れでなければ拒む。
///
/// # 契約
/// - 後: S_OK で何も変えない @test(sake::guests olestream::the_default_host_matches_windows)
pub fn commit(view: HStreams<'_>, (this, _flags): (ComObject, Flags)) -> Result<Answer, Halt> {
    still(&view, this, S_OK)
}

/// `IStream::Revert(this)`。
///
/// # Errors
///
/// 流れでなければ拒む。
///
/// # 契約
/// - 後: S_OK で何も変えない @test(sake::guests olestream::the_default_host_matches_windows)
pub fn revert(view: HStreams<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    still(&view, this, S_OK)
}

/// `IStream::LockRegion(this, libOffset, cb, dwLockType)` と `IStream::UnlockRegion`。
///
/// # Errors
///
/// 流れでなければ拒む。
///
/// # 契約
/// - 後: 引数によらず STG_E_INVALIDFUNCTION @test(sake::guests olestream::the_default_host_matches_windows)
pub fn region(view: HStreams<'_>, (this, _at, _size, _kind): (ComObject, LargeInteger, LargeInteger, Flags)) -> Result<Answer, Halt> {
    still(&view, this, STG_E_INVALIDFUNCTION)
}

/// `IStream::Stat(this, pstatstg, grfStatFlag)`。旗は見ず、名前は NULL。最後のエラーは変えない。
///
/// # Errors
///
/// 流れでない、書けない出力先は扱わない。
///
/// # 契約
/// - 後: 出力先が NULL なら E_INVALIDARG。他は種類と大きさの他が 0 の STATSTG を書いて S_OK @test(sake::guests olestream::the_default_host_matches_windows)
pub fn stat(mut view: HStreams<'_>, (this, out, _flags): (ComObject, StatStgAt, Flags)) -> Result<Answer, Halt> {
    let (_, shared) = view.streams.found(this.0)?;
    if out.at().get() == 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    refuse_fault(view.guest.write_optional_words(out.at(), &status_words(out.width(), shared.size)), Ole32Case::UnwritableOut)?;
    Ok(Answer::new(S_OK))
}
