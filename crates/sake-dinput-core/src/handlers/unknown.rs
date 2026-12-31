//! IUnknown の QueryInterface・AddRef・Release。

use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::com::{Com, Freeing, Release as Freed};
use super::{Desk, Desks, View};
use crate::cases::Dinput8Case;
use crate::device::DI_OK;
use crate::ids::wanted_face;
use crate::object::{Face, Kind};

/// HRESULT の E_NOINTERFACE。
pub const E_NOINTERFACE: u32 = 0x8000_4002;

/// QueryInterface の区画を作った後。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Added {
    /// 照会されたポインタ。
    this: u32,
    /// 作った面。
    face: Face,
    /// 出力先。
    out: Va,
}

/// 参照を増やして、面のポインタ `address` を `out` に書く。
fn answered<D: Desk>(mut view: View<'_, D>, this: u32, address: u32, out: Va) -> Result<Answer, Halt> {
    view.objects.add_ref(this, Halt::Refused(Dinput8Case::NotObject.into()))?;
    view.guest.write(out, &view.word.address(address))?;
    Ok(Answer::new(DI_OK))
}

/// IUnknown::QueryInterface。
///
/// # 契約
/// - 拒む: DirectInput のオブジェクトでないポインタ、NULL の IID か出力先は `Halt` @test(an_interface_is_one_pointer_per_face)
/// - 後: 自分のインターフェイスの A・W・IUnknown なら、面ごとに決まった一つのポインタを書き、参照を一つ増やして S_OK。他は NULL を書いて E_NOINTERFACE。最後のエラーは変えない @test(an_interface_is_one_pointer_per_face) @test(sake::guests dinput8::the_default_host_matches_windows)
pub struct QueryInterface<F>(core::marker::PhantomData<F>);

impl<F: Desks> Operation for QueryInterface<F> {
    type Args = (ComObject, Va, Va);
    type State<'a> = View<'a, F::Desk<'a>>;
    type Ask = Com;
    type Next = Added;

    fn start(mut view: Self::State<'_>, (this, iid, out): Self::Args) -> Result<Step<Com, Added>, Halt> {
        let kind = view.objects.kind(this.0).ok_or(Halt::Refused(Dinput8Case::NotObject.into()))?;
        if iid.get() == 0 || out.get() == 0 {
            return Err(Halt::Refused(Dinput8Case::NullInterfaceOut.into()));
        }
        let wanted = view.guest.read::<16>(iid)?;
        let Some(face) = wanted_face(kind, wanted) else {
            view.guest.write(out, &view.word.address(0))?;
            return Ok(Step::Done(Answer::new(E_NOINTERFACE)));
        };
        match view.objects.face(this.0, face) {
            Some(address) => Ok(Step::Done(answered(view, this.0, address, out)?)),
            None => Ok(Step::Ask(Com::New(kind, face), Added { this: this.0, face, out })),
        }
    }

    fn resume(view: Self::State<'_>, Added { this, face, out }: Added, address: u32) -> Result<Step<Com, Added>, Halt> {
        view.objects.add_face(ComObject(this), face, address).ok_or(Halt::Broken(sake_core::end::Broken::State("面を足す COM のオブジェクトが無い")))?;
        Ok(Step::Done(answered(view, this, address, out)?))
    }
}

/// IUnknown::AddRef。
///
/// # Errors
///
/// DirectInput のオブジェクトでないポインタは拒み、数があふれれば資源の上限。
///
/// # 契約
/// - 後: 参照を一つ増やし、増やした後の数 @test(references_are_counted_until_the_last) @test(sake::guests dinput8::the_default_host_matches_windows)
pub fn add_ref<D: Desk>(view: View<'_, D>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    let refs = view.objects.add_ref(this.0, Halt::Refused(Dinput8Case::NotObject.into()))?;
    Ok(Answer::new(refs))
}

/// IUnknown::Release。
///
/// # 契約
/// - 拒む: DirectInput のオブジェクトでないポインタは `Halt` @test(references_are_counted_until_the_last)
/// - 後: 参照を一つ減らし、減らした後の数。0 なら全ての面のポインタを空ける (IDirectInput8 を放しても、作った装置は残る) @test(references_are_counted_until_the_last) @test(sake::guests dinput8::the_default_host_matches_windows)
pub struct Release<F>(core::marker::PhantomData<F>);

impl<F: Desks> Operation for Release<F> {
    type Args = (ComObject,);
    type State<'a> = View<'a, F::Desk<'a>>;
    type Ask = Com;
    type Next = Freeing;

    fn start(mut view: Self::State<'_>, (this,): Self::Args) -> Result<Step<Com, Freeing>, Halt> {
        let body = view.objects.identity(this.0);
        let (dropped, kind) = view.objects.release_kind(this.0).ok_or(Halt::Refused(Dinput8Case::NotObject.into()))?;
        let faces = match dropped {
            sake_ole32_core::shared::Dropped::Left(left) => return Ok(Step::Done(Answer::new(left))),
            sake_ole32_core::shared::Dropped::Last(faces) => faces,
        };
        let mut freed = Vec::new();
        if let Some(Kind::Device(_, _, device)) = kind {
            view.desk.close(device.feed());
            if let Some(body) = body {
                view.app.forget(body);
            }
            freed.extend(device.event().map(Freed::Event));
        }
        for face in faces {
            freed.push(Freed::Face(face));
        }
        Ok(Freeing::new(freed).step(|rest| rest))
    }

    fn resume(_: Self::State<'_>, rest: Freeing, _: u32) -> Result<Step<Com, Freeing>, Halt> {
        Ok(rest.step(|rest| rest))
    }
}
