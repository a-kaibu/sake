//! EnumDevices・GetDeviceInfo・EnumObjects・GetObjectInfo。並びと中身は [`sake_input_core::dinput::objects`]。

use sake_input_core::dinput::objects::{self, Enumeration, Filter, Form, Request, Wanted};
use sake_save::Save;
use sake_winapi::args::{ComObject, Flags, Param, ValueType};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::{Desk, Desks, E_POINTER, View, device, gear, gear_kind, shape};
use crate::cases::Dinput8Case;
use crate::create::error_after_enumeration;
use crate::device::{DI_OK, DIERR_INVALIDPARAM};
use crate::object::{Edition, Face, Kind};
use sake_winapi::error::WinError;

/// ホストに頼むこと。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Listing {
    /// 最後のエラーを据える。答えは使わない。
    Error(WinError),
    /// 呼び返し `callback` を、構造体 `block` を置いた番地と `context` で呼び、戻り値を聞く。
    Call {
        /// 呼び返し。
        callback: u32,
        /// 構造体のバイト。
        block: Vec<u8>,
        /// 呼び出し側が渡した値。
        context: u32,
    },
}

impl Ask for Listing {
    type Reply = u32;
}

/// 残りの呼び返し。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Series {
    /// 呼び返し。
    callback: u32,
    /// 呼び出し側が渡した値。
    context: u32,
    /// 残りの構造体 (後ろから使う)。
    rest: Vec<Vec<u8>>,
    /// 直前の頼みが呼び返しか (0 の戻り値はそこでだけ止める)。
    called: bool,
}

impl Series {
    /// `blocks` を順に渡す呼び返し。
    fn new(callback: Va, context: u32, mut blocks: Vec<Vec<u8>>) -> Series {
        blocks.reverse();
        Series { callback: callback.get(), context, rest: blocks, called: false }
    }

    /// 次の呼び返し。無ければ DI_OK。
    fn step(mut self) -> Step<Listing, Series> {
        match self.rest.pop() {
            Some(block) => {
                let ask = Listing::Call { callback: self.callback, block, context: self.context };
                self.called = true;
                Step::Ask(ask, self)
            }
            None => Step::Done(Answer::new(DI_OK)),
        }
    }

    /// 頼みの答え `reply` を受けて次へ。呼び返しが FALSE を返せば止める。
    fn returned(self, reply: u32) -> Step<Listing, Series> {
        if self.called && reply == 0 {
            return Step::Done(Answer::new(DI_OK));
        }
        self.step()
    }
}

/// 呼ばれた装置のポインタ `this` の文字の形と世代。
fn form<D: Desk>(view: &View<'_, D>, this: u32) -> Result<Form, Halt> {
    let (edition, _) = gear(view.objects, this)?;
    Ok(Form { classic: edition == Edition::Classic, wide: same_face(view, this) == Face::Wide })
}

/// ポインタ `this` が W の面か。
fn same_face<D: Desk>(view: &View<'_, D>, this: u32) -> Face {
    if view.objects.face(this, Face::Wide) == Some(this) { Face::Wide } else { Face::Ansi }
}

/// 列挙する物の型。
pub trait Listed: 'static {
    /// 呼び出しの引数。
    type Args: sake_winapi::portable::PortableArgs;

    /// 引数を確かめ、呼び返しに渡す構造体を並べる。
    ///
    /// # Errors
    ///
    /// ポインタが合わないか、測っていない引数。
    ///
    /// # 契約
    /// - 後: 列を始めるか、答えを返す @test(the_devices_are_listed_in_order) @test(the_objects_are_listed)
    fn start<D: Desk>(view: &View<'_, D>, args: Self::Args) -> Result<Step<Listing, Series>, Halt>;
}

/// 列挙する操作。呼び返しが FALSE を返せば止め、尽きれば DI_OK。
pub struct Enumerate<F, L>(core::marker::PhantomData<(F, L)>);

impl<F: Desks, L: Listed> Operation for Enumerate<F, L> {
    type Args = L::Args;
    type State<'a> = View<'a, F::Desk<'a>>;
    type Ask = Listing;
    type Next = Series;

    fn start(view: Self::State<'_>, args: L::Args) -> Result<Step<Listing, Series>, Halt> {
        L::start(&view, args)
    }

    fn resume(_: Self::State<'_>, series: Series, reply: u32) -> Result<Step<Listing, Series>, Halt> {
        Ok(series.returned(reply))
    }
}

/// IDirectInput8::EnumDevices — 選ばれた装置で順に呼び返しを呼ぶ。sake の機械にはゲームコントローラーがつながっていない。
///
/// # 契約
/// - 拒む: IDirectInput8 でないポインタと [`objects::enumerate`] の測っていない種類は `Halt` @test(the_devices_are_listed_in_order)
/// - 後: 呼び返しが NULL か知らない旗か種類なら DIERR_INVALIDPARAM で最後のエラーは変えない。他は最後のエラーを [`error_after_enumeration`] にして、装置の DIDEVICEINSTANCE で呼び返しを呼び、呼び返しが FALSE を返せば止める。結果は DI_OK @test(the_devices_are_listed_in_order) @test(sake::guests dinput8::the_default_host_matches_windows) @test(sake::guests dinputobjects::the_default_host_matches_windows) @test(sake::guests dinputwheel::the_default_host_matches_windows)
pub struct Devices;

impl Listed for Devices {
    type Args = (ComObject, ValueType, Va, Param, Flags);

    fn start<D: Desk>(view: &View<'_, D>, (this, kind, callback, context, flags): Self::Args) -> Result<Step<Listing, Series>, Halt> {
        let Some(Kind::Input(edition)) = view.objects.kind(this.0) else {
            return Err(Halt::Refused(Dinput8Case::NotInput.into()));
        };
        if callback.get() == 0 {
            return Ok(Step::Done(Answer::new(DIERR_INVALIDPARAM)));
        }
        let form = Form { classic: edition == Edition::Classic, wide: same_face(view, this.0) == Face::Wide };
        let listed = match objects::enumerate(Request { kind: kind.0, flags: flags.0 }, form.classic) {
            Enumeration::Invalid => return Ok(Step::Done(Answer::new(DIERR_INVALIDPARAM))),
            Enumeration::Unmeasured => return Err(Halt::Refused(Dinput8Case::OtherEnumeration.into())),
            Enumeration::Devices(listed) => listed,
        };
        let size = if form.wide { 0x44C } else { 0x244 };
        let mut blocks = Vec::new();
        for each in listed {
            blocks.push(objects::instance(each, form, size));
        }
        Ok(Step::Ask(Listing::Error(error_after_enumeration(edition)), Series::new(callback, context.0, blocks)))
    }
}

/// IDirectInputDevice8::EnumObjects — 装置のオブジェクトで順に呼び返しを呼ぶ。
///
/// # 契約
/// - 拒む: 装置でないポインタと [`objects::filter`] の測っていない旗は `Halt` @test(the_objects_are_listed)
/// - 後: 呼び返しが NULL か使えない旗なら DIERR_INVALIDPARAM。他は旗に当たるオブジェクトの DIDEVICEOBJECTINSTANCE で順に呼び返しを呼び、FALSE で止める。結果は DI_OK で、最後のエラーは変えない @test(the_objects_are_listed) @test(sake::guests dinputobjects::the_default_host_matches_windows)
pub struct Objects;

impl Listed for Objects {
    type Args = (ComObject, Va, Param, Flags);

    fn start<D: Desk>(view: &View<'_, D>, (this, callback, context, flags): Self::Args) -> Result<Step<Listing, Series>, Halt> {
        let (_, gear) = gear(view.objects, this.0)?;
        let form = form(view, this.0)?;
        if callback.get() == 0 {
            return Ok(Step::Done(Answer::new(DIERR_INVALIDPARAM)));
        }
        let kinds = match objects::filter(flags.0) {
            Filter::Invalid => return Ok(Step::Done(Answer::new(DIERR_INVALIDPARAM))),
            Filter::Unmeasured => return Err(Halt::Refused(Dinput8Case::OtherObjectFilter.into())),
            Filter::Nothing => return Ok(Step::Done(Answer::new(DI_OK))),
            Filter::Kinds(kinds) => kinds,
        };
        let size = if form.wide { 0x240 } else { 0x13C };
        let mut blocks = Vec::new();
        for object in objects::objects(gear_kind(gear), form.classic) {
            if objects::matches(&object, kinds) {
                blocks.push(objects::record(&object, form.wide, size));
            }
        }
        Ok(Series::new(callback, context.0, blocks).step())
    }
}

/// 呼び出し側の構造体を書く装置の関数の、装置の側の様子。
struct Asked {
    gear: sake_input_core::dinput::custom::Kind,
    form: Form,
    size: u32,
}

/// 装置 `this` の構造体を書く先 `out` を確かめ、装置の種類・文字の形・dwSize を読む。`out` が NULL なら E_POINTER、`accepts`
/// の受け取れない dwSize は DIERR_INVALIDPARAM の答え。
fn asked<D: Desk>(view: &mut View<'_, D>, this: u32, out: Va, accepts: fn(u32, bool) -> bool) -> Result<Result<Asked, Answer>, Halt> {
    let (_, held) = gear(view.objects, this)?;
    let form = form(view, this)?;
    if out.get() == 0 {
        return Ok(Err(Answer::new(E_POINTER)));
    }
    let size = u32::from_le_bytes(view.guest.read::<4>(out)?);
    Ok(if accepts(size, form.wide) { Ok(Asked { gear: gear_kind(held), form, size }) } else { Err(Answer::new(DIERR_INVALIDPARAM)) })
}

/// IDirectInputDevice8::GetDeviceInfo — 装置の DIDEVICEINSTANCE。
///
/// # Errors
///
/// 装置でないポインタは拒む。読めないか書けない番地は access violation。
///
/// # 契約
/// - 後: NULL は E_POINTER、受け取れない dwSize ([`objects::instance_size`]) は DIERR_INVALIDPARAM で何も書かない。他は dwSize の長さを書いて DI_OK。最後のエラーは変えない @test(the_device_info_fills_the_asked_size) @test(sake::guests dinputobjects::the_default_host_matches_windows)
pub fn get_device_info<D: Desk>(mut view: View<'_, D>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let instance = device(view.objects, this.0)?.instance();
    let Asked { gear, form, size } = match asked(&mut view, this.0, out, objects::instance_size)? {
        Ok(asked) => asked,
        Err(answer) => return Ok(answer),
    };
    view.guest.write(out, &objects::instance(objects::Listed { gear, instance }, form, size))?;
    Ok(Answer::new(DI_OK))
}

/// IDirectInputDevice8::GetObjectInfo — 置き場か dwType で指したオブジェクトの DIDEVICEOBJECTINSTANCE。
///
/// # Errors
///
/// 装置でないポインタは拒む。読めないか書けない番地は access violation。
///
/// # 契約
/// - 後: NULL は E_POINTER、受け取れない dwSize ([`objects::object_size`]) は DIERR_INVALIDPARAM、指すものが無ければ [`objects::find`] の値で、どれも何も書かない。他は dwSize の長さを書いて DI_OK。最後のエラーは変えない @test(an_object_is_found_by_offset) @test(sake::guests dinputobjects::the_default_host_matches_windows)
pub fn get_object_info<D: Desk>(mut view: View<'_, D>, (this, out, object, how): (ComObject, Va, ValueType, ValueType)) -> Result<Answer, Halt> {
    let held = *device(view.objects, this.0)?;
    let Asked { gear, form, size } = match asked(&mut view, this.0, out, objects::object_size)? {
        Ok(asked) => asked,
        Err(answer) => return Ok(answer),
    };
    let shape = shape(view.formats, held)?;
    let found = match objects::find(&objects::objects(gear, form.classic), shape, Wanted { object: object.0, how: how.0 }) {
        Ok(found) => found,
        Err(result) => return Ok(Answer::new(result)),
    };
    view.guest.write(out, &objects::record(&found, form.wide, size))?;
    Ok(Answer::new(DI_OK))
}
