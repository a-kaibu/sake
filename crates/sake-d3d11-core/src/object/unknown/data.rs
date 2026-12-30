//! オブジェクトに付けるデータ (SetPrivateData・GetPrivateData)。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_winapi::args::{ComObject, DataLength};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Invoke, Returned, Slot};
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_winapi::word::Word;

use super::super::lookup::missing;
use super::{Unknown, face_of};
use crate::cases::D3d11CoreCase;
use crate::lives::Id;
use crate::private::{Fetch, Kept, Private, fetch};

/// S_FALSE。
const S_FALSE: u32 = 1;
/// DXGI_ERROR_NOT_FOUND。
const NOT_FOUND: u32 = 0x887A_0002;
/// DXGI_ERROR_MORE_DATA。
const MORE_DATA: u32 = 0x887A_0003;

/// まだ呼んでいないゲストの方法と、呼び終えたときの戻り値。
#[derive(Clone, Debug, Save)]
pub struct Owed {
    /// 後ろから呼ぶ。AddRef なら `true`。
    rest: Vec<(u32, bool)>,
    /// 戻り値。
    value: u32,
}

type Called = Result<Step<Invoke, Owed>, Halt>;

/// 残りの方法を一つ呼ぶ。無ければ戻り値を答える。
fn call(guest: &mut Guest<'_>, mut owed: Owed) -> Called {
    let Some((object, add)) = owed.rest.pop() else {
        return Ok(Step::Done(Answer::new(owed.value)));
    };
    let slot = if add { Slot::ADD_REF } else { Slot::RELEASE };
    let invoke = Invoke::method(guest, (ComObject(object), Word::Narrow), slot, Vec::new())?;
    Ok(Step::Ask(invoke, owed))
}

/// 面 `this` のオブジェクトと、番地 `name` の名前。
fn named(unknown: &mut Unknown<'_>, this: ComObject, name: Va) -> Result<(Id, [u8; 16]), Halt> {
    let id = face_of(unknown.objects, this.0)?;
    Ok((id, unknown.guest.read::<16>(name)?))
}

/// オブジェクト `id` に付けたデータ。
fn private<'a>(unknown: &'a mut Unknown<'_>, id: Id) -> Result<&'a mut Private, Halt> {
    Ok(&mut unknown.objects.get_mut(id).ok_or_else(|| missing("DXGI のオブジェクトが無い"))?.private)
}

/// どの面でも同じ SetPrivateData。
///
/// # 契約
/// - 拒む: 面でない、読めない番地、大きさのある NULL のデータ
/// - 後: データの番地が NULL で大きさが 0 なら外し、付いていれば S_OK、無ければ S_FALSE。他は写して S_OK。外したゲストのオブジェクトは後で手放す @test(sake_d3d11_core::object::unknown::tests::data_is_kept_under_its_name) @test(sake::guests d3d11make::the_default_host_matches_windows)
pub struct SetPrivateData;

impl Operation for SetPrivateData {
    type Args = (ComObject, Va, DataLength, Va);
    type State<'a> = Unknown<'a>;
    type Ask = Invoke;
    type Next = Owed;

    fn start(mut unknown: Unknown<'_>, (this, name, size, data): Self::Args) -> Called {
        let (id, key) = named(&mut unknown, this, name)?;
        let new = if data.get() == 0 {
            if size.0 != 0 {
                return Err(Halt::Refused(D3d11CoreCase::NullPrivateData.into()));
            }
            None
        } else {
            let length = usize::try_from(size.0).map_err(|_| Halt::Refused(D3d11CoreCase::BadPointer.into()))?;
            Some(Kept::Bytes(unknown.guest.read_vec(data, length)?))
        };
        let removes = new.is_none();
        let old = private(&mut unknown, id)?.replace(key, new);
        unknown.farewells.extend(old.as_ref().and_then(Kept::guest));
        Ok(Step::Done(Answer::new(if removes && old.is_none() { S_FALSE } else { 0 })))
    }

    fn resume(mut unknown: Unknown<'_>, next: Owed, _: Returned) -> Called {
        call(&mut unknown.guest, next)
    }
}

/// どの面でも同じ SetPrivateDataInterface。
///
/// # 契約
/// - 拒む: 面でない、読めない番地
/// - 後: ゲストのオブジェクトを付けて S_OK。新しい物の AddRef、置き換えた古い物の Release の順に呼ぶ @test(sake_d3d11_core::object::unknown::tests::an_interface_is_held_before_the_old_one_is_dropped) @test(sake::guests d3d11tags::the_default_host_matches_windows)
pub struct SetPrivateDataInterface;

impl Operation for SetPrivateDataInterface {
    type Args = (ComObject, Va, ComObject);
    type State<'a> = Unknown<'a>;
    type Ask = Invoke;
    type Next = Owed;

    fn start(mut unknown: Unknown<'_>, (this, name, object): Self::Args) -> Called {
        let (id, key) = named(&mut unknown, this, name)?;
        let new = Kept::Object(object.0);
        let added = new.guest();
        let old = private(&mut unknown, id)?.replace(key, Some(new));
        let mut rest: Vec<(u32, bool)> = old.as_ref().and_then(Kept::guest).map(|object| (object, false)).into_iter().collect();
        rest.extend(added.map(|object| (object, true)));
        call(&mut unknown.guest, Owed { rest, value: 0 })
    }

    fn resume(mut unknown: Unknown<'_>, next: Owed, _: Returned) -> Called {
        call(&mut unknown.guest, next)
    }
}

/// どの面でも同じ GetPrivateData。
///
/// # 契約
/// - 拒む: 面でない、読み書きできない番地
/// - 後: 大きさを書き、足りれば写して S_OK (ゲストのオブジェクトは AddRef を呼ぶ)、足りなければ DXGI_ERROR_MORE_DATA、無ければ DXGI_ERROR_NOT_FOUND @test(sake_d3d11_core::object::unknown::tests::data_is_kept_under_its_name) @test(sake::guests d3d11make::the_default_host_matches_windows)
pub struct GetPrivateData;

impl Operation for GetPrivateData {
    type Args = (ComObject, Va, Va, Va);
    type State<'a> = Unknown<'a>;
    type Ask = Invoke;
    type Next = Owed;

    fn start(mut unknown: Unknown<'_>, (this, name, size, data): Self::Args) -> Called {
        let (id, key) = named(&mut unknown, this, name)?;
        let [room] = unknown.guest.words::<1>(size)?;
        let room = usize::try_from(room).map_err(|_| Halt::Refused(D3d11CoreCase::BadPointer.into()))?;
        let stored = private(&mut unknown, id)?.get(&key).cloned();
        let bytes = stored.as_ref().map(Kept::bytes);
        let answer = fetch(bytes.as_ref().map(Vec::len), (data.get() != 0).then_some(room));
        let bytes = bytes.absent_default(Absent::NotFound);
        let length = u32::try_from(bytes.len()).map_err(|_| Halt::Refused(D3d11CoreCase::BadPointer.into()))?;
        unknown.guest.write(size, &length.to_le_bytes())?;
        let value = match answer {
            Fetch::Missing => NOT_FOUND,
            Fetch::Short => MORE_DATA,
            Fetch::Size | Fetch::Copy => 0,
        };
        let mut rest = Vec::new();
        if answer == Fetch::Copy {
            unknown.guest.write(data, &bytes)?;
            rest.extend(stored.as_ref().and_then(Kept::guest).map(|object| (object, true)));
        }
        call(&mut unknown.guest, Owed { rest, value })
    }

    fn resume(mut unknown: Unknown<'_>, next: Owed, _: Returned) -> Called {
        call(&mut unknown.guest, next)
    }
}
