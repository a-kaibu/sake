//! 私有のデータの方法。持たせるのはバイトの写しか、参照を一つ持つインターフェイス。

use sake_core::end::Broken;
use sake_num::host_len;
use sake_winapi::args::{ComObject, DataLength, Flags};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{give, stopped};
use crate::common::lives::{Cleanup, release, retain};
use crate::common::reclaim::Reclaiming;
use crate::common::table::{Object, Table};
use crate::common::{D3D_OK, Guid, INVALIDCALL, NOTFOUND, OUTOFMEMORY, PRIVATE_LIMIT, Unsized, sized};
use crate::d3d9::calling::{Calling, read_words, refused};
use crate::d3d9::cases::D3d9Case;
use crate::d3d9::object::{Kind, Private};

/// D3DSPD_IUNKNOWN。
const BY_REFERENCE: u32 = 1;
/// インターフェイスのポインタの大きさ。
const POINTER: u32 = 4;

/// 番地 `this` のオブジェクト。
fn object(objects: &mut Table<Kind, Private>, this: u32) -> Result<&mut Object<Kind, Private>, Halt> {
    objects.get_mut(&this).ok_or_else(|| refused(D3d9Case::NotDirect3dObject))
}

/// もうどのオブジェクトも持たないデータ `given` を手放す。
///
/// # 契約
/// - 拒む: 持たせたオブジェクトを消せなければ止まる
/// - 後: オブジェクトなら、その参照が一つ減り、返すものがある @test(tests::an_interface_is_referenced_while_kept)
fn drop_private(objects: &mut Table<Kind, Private>, given: Option<Private>) -> Result<Cleanup<Va>, Halt> {
    match given {
        Some(Private::Object(held)) => Ok(release(objects, held).map_err(stopped)?.1),
        Some(Private::Bytes(_)) | None => Ok(Cleanup::default()),
    }
}

/// IDirect3DResource9::SetPrivateData の、答えと返すもの。
pub struct SetPrivateData;

impl Reclaiming for SetPrivateData {
    type Args = (ComObject, Va, Va, DataLength, Flags);
    type State<'a> = Calling<'a>;

    /// IDirect3DResource9::SetPrivateData。
    ///
    /// # 契約
    /// - 拒む: オブジェクトでない、測っていない旗、大きすぎるデータ、読めない引数、Direct3D 9 のものでないインターフェイスなら止まる
    /// - 後: 旗 0 ならバイトの写しを、D3DSPD_IUNKNOWN なら参照を一つ増やしたオブジェクトを持たせて D3D_OK。前に持たせたものは手放す。大きさ 0 の写しは E_OUTOFMEMORY で何も持たせず、4 でない大きさのインターフェイスは何も変えず INVALIDCALL @test(tests::private_bytes_come_back) @test(tests::an_interface_is_referenced_while_kept)
    /// - 失敗: 変えうる objects — 持たせた後で前のものを消せずに止まる
    fn run(state: Calling<'_>, (this, key, data, size, flags): Self::Args) -> Result<(u32, Cleanup<Va>), Halt> {
        let Calling { objects, mut guest } = state;
        object(objects, this.0)?;
        let key: Guid = read_words(&mut guest, key)?;
        let given = match (flags.0, size.0) {
            (BY_REFERENCE, POINTER) => {
                retain(objects, data.get()).map_err(stopped)?;
                Private::Object(data.get())
            }
            (BY_REFERENCE, _) => return Ok((INVALIDCALL, Cleanup::default())),
            (0, 0) => {
                let before = object(objects, this.0)?.private.remove(&key);
                return Ok((OUTOFMEMORY, drop_private(objects, before)?));
            }
            (0, ..=PRIVATE_LIMIT) => Private::Bytes(guest.read_vec(data, host_len(size.0)).map_err(|_| refused(D3d9Case::UnreadableArgs))?),
            _ => return Err(refused(D3d9Case::PrivateData)),
        };
        let before = object(objects, this.0)?.private.insert(key, given);
        Ok((D3D_OK, drop_private(objects, before)?))
    }
}

/// IDirect3DResource9::GetPrivateData。
///
/// # 契約
/// - 拒む: オブジェクトでない、読めない引数、書けない出力先なら止まる
/// - 後: 値と大きさを書いて D3D_OK で、オブジェクトなら参照が一つ増える。`data` が NULL なら大きさだけを書いて D3D_OK、足りない大きさなら要る大きさを書いて D3DERR_MOREDATA、無い番号は何も書かず D3DERR_NOTFOUND @test(tests::private_bytes_come_back) @test(tests::an_interface_is_referenced_while_kept)
/// - 失敗: 変えうる objects — 参照を増やした後で書けずに止まる
pub fn get_private_data(state: Calling<'_>, (this, key, data, size): (ComObject, Va, Va, Va)) -> Result<Answer, Halt> {
    let Calling { objects, mut guest } = state;
    let key: Guid = read_words(&mut guest, key)?;
    let Some(given) = object(objects, this.0)?.private.get(&key).cloned() else {
        return Ok(Answer::new(NOTFOUND));
    };
    let len = match &given {
        Private::Bytes(bytes) => u32::try_from(bytes.len()).map_err(|_| Halt::Broken(Broken::State("私有のデータの大きさ")))?,
        Private::Object(_) => POINTER,
    };
    let early = sized(&mut guest, (data, size), len).map_err(|side| {
        refused(match side {
            Unsized::Unreadable => D3d9Case::UnreadableArgs,
            Unsized::Unwritable => D3d9Case::UnwritableOut,
        })
    })?;
    if let Some(answer) = early {
        return Ok(Answer::new(answer));
    }
    match given {
        Private::Bytes(bytes) => guest.write(data, &bytes).map_err(|_| refused(D3d9Case::UnwritableOut))?,
        Private::Object(held) => {
            give(objects, &mut guest, held, data)?;
        }
    }
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DResource9::FreePrivateData の、答えと返すもの。
pub struct FreePrivateData;

impl Reclaiming for FreePrivateData {
    type Args = (ComObject, Va);
    type State<'a> = Calling<'a>;

    /// IDirect3DResource9::FreePrivateData。
    ///
    /// # 契約
    /// - 拒む: オブジェクトでない、読めない引数、持たせたオブジェクトを消せなければ止まる
    /// - 後: 番号のデータを手放して D3D_OK。無い番号は D3DERR_NOTFOUND @test(tests::private_bytes_come_back)
    /// - 失敗: 変えうる objects — 番号を外した後で持たせたオブジェクトを消せずに止まる
    fn run(state: Calling<'_>, (this, key): Self::Args) -> Result<(u32, Cleanup<Va>), Halt> {
        let Calling { objects, mut guest } = state;
        let key: Guid = read_words(&mut guest, key)?;
        let before = object(objects, this.0)?.private.remove(&key);
        let answer = if before.is_some() { D3D_OK } else { NOTFOUND };
        Ok((answer, drop_private(objects, before)?))
    }
}
