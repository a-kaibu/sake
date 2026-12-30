//! SHCreateMemStream の流れの、その場で済む IStream の方法。

use sake_winapi::args::{ComObject, DataLength, Flags, Offset, SeekOrigin};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, refuse_fault};

use super::face::{E_NOINTERFACE, Face, Plain, face};
use super::streams::MemStreams;
use super::Seek;
use crate::cases::ShlwapiCase;

/// S_OK と S_FALSE。
pub(super) const S_OK: u32 = 0;
const S_FALSE: u32 = 1;
/// STGTY_STREAM と STGM_READWRITE。
const STGTY_STREAM: u32 = 2;
const STGM_READWRITE: u32 = 2;

/// 流れの関数が借りるもの。
pub struct Streams<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// 作った流れの全て。
    pub streams: &'a mut MemStreams,
}

/// NULL でない出力先 `out` に語を書く。
pub(super) fn put_optional(guest: &mut Guest<'_>, out: Va, words: &[u32]) -> Result<(), Halt> {
    if out.get() == 0 {
        return Ok(());
    }
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    guest.write(out, &bytes)
}

/// ゲストのメモリの `from` から `count` バイト。読めなければ扱わない使い方。
pub(super) fn contents(guest: &mut Guest<'_>, from: u32, count: u32) -> Result<Vec<u8>, Halt> {
    if count == 0 {
        return Ok(Vec::new());
    }
    refuse_fault(guest.read_vec(Va::new(from), sake_num::host_len(count)), ShlwapiCase::UnreadableStreamData)
}

/// 中身のブロックの `to` に `bytes` を書く。書けなければ扱わない使い方。
pub(super) fn store(guest: &mut Guest<'_>, to: u32, bytes: &[u8]) -> Result<(), Halt> {
    refuse_fault(guest.write(Va::new(to), bytes), ShlwapiCase::OutOfHeap)
}

/// 流れ `this` の今の位置から `count` バイトまで読み、位置を進める。
pub(super) fn take_bytes(view: &mut Streams<'_>, this: u32, count: u32) -> Result<Vec<u8>, Halt> {
    let now = view.streams.now(this)?;
    let bytes = contents(&mut view.guest, now.place(), now.cursor().readable(count))?;
    view.streams.seek_to(this, now.cursor().read(count).position)?;
    Ok(bytes)
}

/// `IStream::QueryInterface(this, riid, ppv)`。
///
/// # Errors
///
/// この流れでないポインタ、IMarshal と IAgileObject、NULL の出力先は扱わない。触れない番地は access violation。
pub fn query_interface(mut view: Streams<'_>, (this, iid, out): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    view.streams.now(this.0)?;
    if out.get() == 0 {
        return Err(Halt::Refused(ShlwapiCase::NullStreamOut.into()));
    }
    let wanted = view.guest.read::<16>(iid)?;
    let (found, answer) = match face(&wanted) {
        Face::Same => {
            view.streams.add_ref(this.0)?;
            (this.0, S_OK)
        }
        Face::Marshaled => return Err(Halt::Refused(ShlwapiCase::MarshaledStream.into())),
        Face::Unknown => (0, E_NOINTERFACE),
    };
    put_optional(&mut view.guest, out, &[found])?;
    Ok(Answer::new(answer))
}

/// `IStream::AddRef(this)`。
///
/// # Errors
///
/// この流れでないポインタは扱わない。数があふれれば上限。
pub fn add_ref(view: Streams<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    view.streams.add_ref(this.0).map(Answer::new)
}

/// `IStream::Read(this, pv, cb, pcbRead)`。
///
/// # Errors
///
/// この流れでないポインタは扱わない。書けない出力先は access violation。
pub fn read(mut view: Streams<'_>, (this, buffer, count, done): (ComObject, Va, DataLength, Va)) -> Result<Answer, Halt> {
    let bytes = take_bytes(&mut view, this.0, count.0)?;
    if !bytes.is_empty() {
        view.guest.write(buffer, &bytes)?;
    }
    let got = u32::try_from(bytes.len()).map_err(|_| Halt::Broken(sake_core::end::Broken::State("読んだ数")))?;
    put_optional(&mut view.guest, done, &[got])?;
    Ok(Answer::new(if count.0 != 0 && got == 0 { S_FALSE } else { S_OK }))
}

/// `IStream::Seek(this, dlibMove, dwOrigin, plibNewPosition)`。移動の上の 32 ビットは見ない。
///
/// # Errors
///
/// この流れでないポインタは扱わない。書けない出力先は access violation。
pub fn seek(mut view: Streams<'_>, (this, by, _above, origin, out): (ComObject, Offset, Offset, SeekOrigin, Va)) -> Result<Answer, Halt> {
    let now = view.streams.now(this.0)?;
    match now.cursor().sought(Seek { by: by.0, origin: origin.0 }) {
        Ok(position) => {
            view.streams.seek_to(this.0, position)?;
            put_optional(&mut view.guest, out, &[position, 0])?;
            Ok(Answer::new(S_OK))
        }
        Err(answer) => Ok(Answer::new(answer)),
    }
}

/// 流れ `this` を確かめて、決まった答え `plain` を返す。
fn plain(view: &Streams<'_>, this: ComObject, plain: Plain) -> Result<Answer, Halt> {
    view.streams.now(this.0)?;
    Ok(Answer::new(plain.answer()))
}

/// `IStream::Commit(this, grfCommitFlags)`。
///
/// # Errors
///
/// この流れでないポインタは扱わない。
pub fn commit(view: Streams<'_>, (this, _flags): (ComObject, Flags)) -> Result<Answer, Halt> {
    plain(&view, this, Plain::Commit)
}

/// `IStream::Revert(this)`。
///
/// # Errors
///
/// この流れでないポインタは扱わない。
pub fn revert(view: Streams<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    plain(&view, this, Plain::Revert)
}

/// `IStream::LockRegion(this, libOffset, cb, dwLockType)`。
///
/// # Errors
///
/// この流れでないポインタは扱わない。
pub fn lock_region(view: Streams<'_>, (this, _at, _at_above, _size, _size_above, _kind): (ComObject, Offset, Offset, DataLength, Offset, Flags)) -> Result<Answer, Halt> {
    plain(&view, this, Plain::LockRegion)
}

/// `IStream::UnlockRegion(this, libOffset, cb, dwLockType)`。
///
/// # Errors
///
/// この流れでないポインタは扱わない。
pub fn unlock_region(view: Streams<'_>, (this, _at, _at_above, _size, _size_above, _kind): (ComObject, Offset, Offset, DataLength, Offset, Flags)) -> Result<Answer, Halt> {
    plain(&view, this, Plain::UnlockRegion)
}

/// `IStream::Stat(this, pstatstg, grfStatFlag)`。旗は見ず、名前は NULL。
///
/// # Errors
///
/// この流れでないポインタと NULL の出力先は扱わない。書けない出力先は access violation。
pub fn stat(mut view: Streams<'_>, (this, out, _flags): (ComObject, Va, Flags)) -> Result<Answer, Halt> {
    let now = view.streams.now(this.0)?;
    if out.get() == 0 {
        return Err(Halt::Refused(ShlwapiCase::NullStreamOut.into()));
    }
    let words = [0, STGTY_STREAM, now.data.length, 0, 0, 0, 0, 0, 0, 0, STGM_READWRITE, 0, 0, 0, 0, 0, 0, 0];
    put_optional(&mut view.guest, out, &words)?;
    Ok(Answer::new(S_OK))
}

#[cfg(test)]
mod tests;
