//! IDirectInput と装置を作る。

use sake_save::Save;
use sake_winapi::args::{ComObject, Hinstance, Revision};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::{PortableArgs, WordOut};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::com::Com;
use super::unknown::E_NOINTERFACE;
use super::{Desk, Desks, E_POINTER, View, encoding_of};
use crate::cases::Dinput8Case;
use crate::create::version_failure;
use crate::device::{DI_OK, DIERR_INVALIDPARAM, Device};
use crate::ids::{DeviceGuid, device_of, wanted_face};
use crate::object::{Edition, Face, Gear, Kind};

/// DIERR_DEVICENOTREG。
const DIERR_DEVICENOTREG: u32 = 0x8004_0154;

/// 作る物と書く先。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Made {
    /// 種類。
    kind: Kind,
    /// 面。
    face: Face,
    /// 出力先。
    out: Va,
}

/// 作るか、答えを返すか。
pub enum Plan {
    /// 答える。
    Done(Answer),
    /// 作って出力先へ書く。
    Make(Made),
}

/// 作る関数の引数の確かめ方。
pub trait Method: 'static {
    /// 呼び出しの引数。
    type Args: PortableArgs;

    /// 引数を確かめ、作る物を決める。
    ///
    /// # Errors
    ///
    /// ポインタが合わないか、測っていない引数。
    ///
    /// # 契約
    /// - 後: 作るか、答えを返す @test(a_new_object_is_written_to_the_output)
    fn start<D: Desk>(view: &mut View<'_, D>, args: Self::Args) -> Result<Plan, Halt>;
}

/// オブジェクトを作る操作。作った番地を出力先へ書いて DI_OK。最後のエラーは、IDirectInput と dinput8.dll の装置では Windows が
/// DLL の道筋を尋ねた跡の ERROR_INSUFFICIENT_BUFFER、dinput.dll の装置では 0 になる。
pub struct Create<F, M>(core::marker::PhantomData<(F, M)>);

impl<F: Desks, M: Method> Operation for Create<F, M> {
    type Args = M::Args;
    type State<'a> = View<'a, F::Desk<'a>>;
    type Ask = Com;
    type Next = Made;

    fn start(mut view: Self::State<'_>, args: M::Args) -> Result<Step<Com, Made>, Halt> {
        Ok(match M::start(&mut view, args)? {
            Plan::Done(answer) => Step::Done(answer),
            Plan::Make(made) => Step::Ask(Com::New(made.kind, made.face), made),
        })
    }

    fn resume(mut view: Self::State<'_>, Made { kind, face, out }: Made, address: u32) -> Result<Step<Com, Made>, Halt> {
        view.objects.insert(face, address, kind);
        view.guest.write(out, &view.word.address(address))?;
        let error = match kind {
            Kind::Input(_) | Kind::Device(Edition::Eight, _, _) => WinError::INSUFFICIENT_BUFFER,
            Kind::Device(Edition::Classic, _, _) => WinError::SUCCESS,
        };
        Ok(Step::Done(Answer::fail(error, DI_OK)))
    }
}

/// 出力先に NULL を書いて `answer` を返す。
fn refused<D: Desk>(view: &mut View<'_, D>, out: Va, answer: Answer) -> Result<Plan, Halt> {
    view.guest.write(out, &view.word.address(0))?;
    Ok(Plan::Done(answer))
}

/// 新しいオブジェクトを求める GUID (集約しない)。
fn requested<D: Desk>(view: &mut View<'_, D>, at: Va, outer: ComObject) -> Result<[u8; 16], Halt> {
    if outer.0 != 0 {
        return Err(Halt::Refused(Dinput8Case::Aggregated.into()));
    }
    view.guest.read::<16>(at)
}

/// モジュールと版を確かめて、世代 `edition` の IDirectInput を `face` のポインタで作る。NULL のモジュールは (版に依らず)
/// E_INVALIDARG で最後のエラーは 0、作れない版は [`version_failure`] の値で最後のエラーは ERROR_INSUFFICIENT_BUFFER。
fn new_input<D: Desk>(view: &mut View<'_, D>, (instance, version, out): (Hinstance, Revision, Va), (edition, face): (Edition, Face)) -> Result<Plan, Halt> {
    if instance.0 == 0 {
        return refused(view, out, Answer::fail(WinError::SUCCESS, DIERR_INVALIDPARAM));
    }
    if view.desk.image_of(instance.0) != Some(instance.0) {
        return Err(Halt::Refused(Dinput8Case::OtherInstance.into()));
    }
    if let Some(failure) = version_failure(edition, version.0) {
        return refused(view, out, Answer::fail(WinError::INSUFFICIENT_BUFFER, failure));
    }
    Ok(Plan::Make(Made { kind: Kind::Input(edition), face, out }))
}

/// DirectInput8Create — IDirectInput8 を作る。
///
/// # 契約
/// - 拒む: 集約、読み込んだイメージの基底でないモジュールは `Halt` @test(a_new_object_is_written_to_the_output)
/// - 後: 出力先が NULL なら E_POINTER。IDirectInput8A・W・IUnknown の他の IID は NULL を書いて E_NOINTERFACE (どちらも最後のエラーは変えない)。他は [`new_input`] の答え @test(a_new_object_is_written_to_the_output) @test(sake::guests dinput8::the_default_host_matches_windows)
pub struct DirectInput8Create;

impl Method for DirectInput8Create {
    type Args = (Hinstance, Revision, Va, WordOut, ComObject);

    fn start<D: Desk>(view: &mut View<'_, D>, (instance, version, iid, out, outer): Self::Args) -> Result<Plan, Halt> {
        let out = out.at();
        if out.get() == 0 {
            return Ok(Plan::Done(Answer::new(E_POINTER)));
        }
        let wanted = requested(view, iid, outer)?;
        let Some(face) = wanted_face(Kind::Input(Edition::Eight), wanted) else {
            return refused(view, out, Answer::new(E_NOINTERFACE));
        };
        new_input(view, (instance, version, out), (Edition::Eight, face))
    }
}

/// DirectInputCreateA — IDirectInputA を作る。
///
/// # 契約
/// - 拒む: 集約と NULL のモジュールか作れない版の組、読み込んだイメージの基底でないモジュールは `Halt` @test(a_new_object_is_written_to_the_output)
/// - 後: 出力先が NULL なら E_POINTER、集約は NULL を書いて E_INVALIDARG (どちらも最後のエラーは変えない)。他は [`new_input`] の A のポインタの答え @test(sake::guests dinput5::the_default_host_matches_windows)
pub struct DirectInputCreateA;

impl Method for DirectInputCreateA {
    type Args = (Hinstance, Revision, Va, ComObject);

    fn start<D: Desk>(view: &mut View<'_, D>, (instance, version, out, outer): Self::Args) -> Result<Plan, Halt> {
        if out.get() == 0 {
            return Ok(Plan::Done(Answer::new(E_POINTER)));
        }
        if outer.0 != 0 {
            if instance.0 == 0 || version_failure(Edition::Classic, version.0).is_some() {
                return Err(Halt::Refused(Dinput8Case::Aggregated.into()));
            }
            return refused(view, out, Answer::new(DIERR_INVALIDPARAM));
        }
        new_input(view, (instance, version, out), (Edition::Classic, Face::Ansi))
    }
}

/// DirectInputCreateEx — `iid` の IDirectInput を作る。
///
/// # 契約
/// - 拒む: 集約、読み込んだイメージの基底でないモジュールは `Halt` @test(a_new_object_is_written_to_the_output)
/// - 後: 出力先が NULL なら E_POINTER。三つの版の IDirectInput の A・W の他の IID (IUnknown も) は、出力先に書かずに E_NOINTERFACE (どちらも最後のエラーは変えない)。他は [`new_input`] の IID の面のポインタの答え @test(sake::guests dinput7::the_default_host_matches_windows)
pub struct DirectInputCreateEx;

impl Method for DirectInputCreateEx {
    type Args = (Hinstance, Revision, Va, Va, ComObject);

    fn start<D: Desk>(view: &mut View<'_, D>, (instance, version, iid, out, outer): Self::Args) -> Result<Plan, Halt> {
        if out.get() == 0 {
            return Ok(Plan::Done(Answer::new(E_POINTER)));
        }
        let wanted = requested(view, iid, outer)?;
        match wanted_face(Kind::Input(Edition::Classic), wanted) {
            Some(face @ (Face::Ansi | Face::Wide)) => new_input(view, (instance, version, out), (Edition::Classic, face)),
            Some(Face::Unknown) | None => Ok(Plan::Done(Answer::new(E_NOINTERFACE))),
        }
    }
}

/// 装置の GUID `wanted` の新しい装置を、世代 `edition` の `face` のポインタで作る。GUID_SysKeyboard と GUID_SysMouse は
/// 作り、他の GUID は NULL を書いて DIERR_DEVICENOTREG で最後のエラーは 0。
fn new_device<D: Desk>(view: &mut View<'_, D>, wanted: [u8; 16], (edition, face, out): (Edition, Face, Va)) -> Result<Plan, Halt> {
    let kind = match device_of(wanted) {
        DeviceGuid::Keyboard(instance) => Kind::Device(edition, Gear::Keyboard, Device::new(instance)),
        DeviceGuid::Mouse(instance) => {
            let travel = view.desk.travel(edition, 0);
            Kind::Device(edition, Gear::Mouse(travel), Device::new(instance))
        }
        DeviceGuid::OtherSystem => return Err(Halt::Refused(Dinput8Case::OtherDevice.into())),
        DeviceGuid::Unknown => return refused(view, out, Answer::fail(WinError::SUCCESS, DIERR_DEVICENOTREG)),
    };
    Ok(Plan::Make(Made { kind, face, out }))
}

/// 呼ばれた IDirectInput の世代。
fn input_edition<D: Desk>(view: &View<'_, D>, this: ComObject) -> Result<Edition, Halt> {
    match view.objects.kind(this.0) {
        Some(Kind::Input(edition)) => Ok(edition),
        _ => Err(Halt::Refused(Dinput8Case::NotInput.into())),
    }
}

/// IDirectInput8::CreateDevice — 装置を作る。
///
/// # 契約
/// - 拒む: IDirectInput8 でないポインタ、集約、システムのキーボードとマウスの他の dinput.h の決まった装置は `Halt` @test(a_new_object_is_written_to_the_output)
/// - 後: GUID か出力先が NULL なら E_POINTER で最後のエラーは変えない。他は呼ばれた面と同じ A か W で [`new_device`] の答え @test(a_new_object_is_written_to_the_output) @test(sake::guests dinput8::the_default_host_matches_windows) @test(sake::guests dinput7::the_default_host_matches_windows) @test(sake::guests dinputformat::the_default_host_matches_windows)
pub struct CreateDevice;

impl Method for CreateDevice {
    type Args = (ComObject, Va, Va, ComObject);

    fn start<D: Desk>(view: &mut View<'_, D>, (this, device, out, outer): Self::Args) -> Result<Plan, Halt> {
        let edition = input_edition(view, this)?;
        if device.get() == 0 || out.get() == 0 {
            return Ok(Plan::Done(Answer::new(E_POINTER)));
        }
        let wanted = requested(view, device, outer)?;
        let face = encoding_of(view.objects, this.0).pick(Face::Ansi, Face::Wide);
        new_device(view, wanted, (edition, face, out))
    }
}

/// IDirectInput7::CreateDeviceEx — 装置を、求める IID のポインタで作る。
///
/// # 契約
/// - 拒む: IDirectInput でないポインタ、集約、NULL の IID、[`new_device`] の拒むものは `Halt` @test(a_new_object_is_written_to_the_output)
/// - 後: 出力先が NULL なら E_POINTER。装置の持たない IID は NULL を書いて E_NOINTERFACE (装置の GUID より先に確かめる)。装置の GUID が NULL なら NULL を書いて E_POINTER。どれも最後のエラーは変えない。他は IID の面のポインタで [`new_device`] の答え @test(sake::guests dinput7::the_default_host_matches_windows)
pub struct CreateDeviceEx;

impl Method for CreateDeviceEx {
    type Args = (ComObject, Va, Va, Va, ComObject);

    fn start<D: Desk>(view: &mut View<'_, D>, (this, device, iid, out, outer): Self::Args) -> Result<Plan, Halt> {
        let edition = input_edition(view, this)?;
        if out.get() == 0 {
            return Ok(Plan::Done(Answer::new(E_POINTER)));
        }
        if iid.get() == 0 {
            return Err(Halt::Refused(Dinput8Case::NullInterfaceOut.into()));
        }
        let iid = requested(view, iid, outer)?;
        let Some(face) = wanted_face(Kind::Device(edition, Gear::Keyboard, Device::NEW), iid) else {
            return refused(view, out, Answer::new(E_NOINTERFACE));
        };
        if device.get() == 0 {
            return refused(view, out, Answer::new(E_POINTER));
        }
        let wanted = requested(view, device, outer)?;
        new_device(view, wanted, (edition, face, out))
    }
}
