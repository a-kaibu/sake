//! WIC のビットマップへの描画先。ビットマップの方法を呼ぶ順と画素の写し方は [`sake_d2d1_core::wictarget`]。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::ComObject;
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_winapi::invoke::{Invoke, Returned};
use sake::win::series::{Method, methods};
use sake_d2d1_core::wictarget::{self as calls, Begin, Beginning, Call, Drawn, Held, Unmeasured, Wicking};
use sake_save::Save;
use sake_vector::form::{self, PREMULTIPLIED};
use sake_vector::image::Image;

use super::D2d1;
use super::bitmap::Bitmap;
use super::cases::D2d1Case;
use super::device::Device;
use super::object::{Object, Thing, create, release};
use super::target::{Place, Target, change, target};

/// 方法の名前。
const CREATE: &str = "ID2D1Factory2::CreateWicBitmapRenderTarget";
/// 描き始める方法の名前。
const BEGIN: &str = "ID2D1RenderTarget::BeginDraw";
/// 描き終える方法の名前。
const END: &str = "ID2D1RenderTarget::EndDraw";
/// WICBitmapLockRead と WICBitmapLockWrite。
const LOCK_BOTH: u32 = 3;

/// ビットマップの方法を呼んだ後の続き。
#[derive(Clone, Copy, Debug, Save)]
pub enum Step {
    /// 描き始めている。
    Beginning {
        /// 描画先。
        target: u32,
        /// 戻りを待つ呼び出し。
        step: Beginning,
        /// ロックを取った後に参照を替える描画の設定 (新しい設定、前の設定)。
        params: Option<[u32; 2]>,
    },
}

/// 呼び出し `call` をして、戻ったら `step` を続ける。
///
/// # 契約
/// - 拒む: 表を読めなければ access violation の答え
/// - 後: 方法の呼び出し @test(sake::guests d2dwictarget::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Call, Step) -> Result<Reply, End>)]
fn ask(ctx: &mut Ctx<'_, '_, D2d1>, call: Call, step: Step) -> Result<Reply, End> {
    let out = || Arg::Block(vec![0; 4]);
    let (object, slot, args) = match call {
        Call::AddRef(object) => (object, 1, Vec::new()),
        Call::Release(object) => (object, 2, Vec::new()),
        Call::Size(source) => (source, 3, vec![out(), out()]),
        Call::Format(source) => (source, 4, vec![Arg::Block(vec![0; 16])]),
        Call::Lock { bitmap, size: [width, height] } => {
            let whole = [0, 0, width, height].iter().flat_map(|word: &u32| word.to_le_bytes()).collect();
            (bitmap, 8, vec![Arg::Block(whole), Arg::Value(LOCK_BOTH), out()])
        }
        Call::Data(lock) => (lock, 5, vec![out(), out()]),
        Call::Stride(lock) => (lock, 4, vec![out()]),
    };
    match ctx.method_at(ComObject(object), slot)? {
        Ok(function) => {
            let args = core::iter::once(Arg::Value(object)).chain(args).collect();
            Ok(sake::win::leaf::call(ctx, function, args, &super::Next::Target(step)))
        }
        Err(raised) => Ok(raised),
    }
}

/// 大きさと形式の決まった描画先を作る。
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Drawn) -> Result<u32, End>)]
fn make(ctx: &mut Ctx<'_, '_, D2d1>, Drawn { job, format, dots, pixels }: Drawn) -> Result<u32, End> {
    // 透けを見ない描画先も、描く画素の透けは元の画素の透けに掛けて重ねる (guest/d2dwictarget.golden の BGR32)。
    let drawn = form::Format { alpha: PREMULTIPLIED, ..format };
    let image = Image::new(pixels, drawn).ok_or(unsupported(CREATE, D2d1Case::HugeImage))?;
    let device = create(ctx, CREATE, Object::Device(Device::new(job.factory, None)))?;
    let bitmap = create(ctx, CREATE, Object::Owned(device, Thing::Bitmap(Bitmap::plain(image, dots))))?;
    let place = Place::Wic { kind: job.kind, source: job.source, bitmap, held: None };
    let made = Target::new(job.factory, place, (pixels, format), dots);
    let addr = create(ctx, CREATE, Object::Owned(device, Thing::Target(Box::new(made))))?;
    release(ctx, (ComObject(bitmap),))?;
    release(ctx, (ComObject(device),))?;
    Ok(addr)
}

impl Carry<D2d1> for Wicking {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D2d1>, keep: Keep<N>) -> Result<Carried<Returned, N>, End> {
        match self {
            Self::Call(invoke) => invoke.carry(ctx, keep),
            Self::Make(drawn) => Ok(Carried::Now(Returned { value: make(ctx, drawn)?, blocks: Vec::new() }, keep)),
        }
    }

    fn received(arrived: Arrived<'_>) -> Result<Returned, End> {
        <Invoke as Carry<D2d1>>::received(arrived)
    }
}

/// 描画先 `this` が持つロックが無い WIC の描画先なら、描き始めの呼び出しを始める。それ以外は `None`。
///
/// # 契約
/// - 拒む: 描画先のポインタでなければ `End`
/// - 後: ビットマップの GetSize の呼び出し @test(sake::guests d2dwictarget::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, u32) -> Result<Option<Reply>, End>)]
pub(super) fn begin(ctx: &mut Ctx<'_, '_, D2d1>, this: u32) -> Result<Option<Reply>, End> {
    let held = target(ctx.dll(), BEGIN, this)?;
    let Place::Wic { source, held: None, .. } = held.place else { return Ok(None) };
    if held.scene.drawing() {
        return Ok(None);
    }
    let params = (held.params != 0 && held.params != held.cached).then_some([held.params, held.cached]);
    if let Some([new, _]) = params {
        change(ctx, BEGIN, this)?.cached = new;
    }
    let step = Step::Beginning { target: this, step: Beginning::Sized { source }, params };
    ask(ctx, Call::Size(source), step).map(Some)
}

/// ロック `held` の画素を読んで、描画先 `this` の画素にする。
fn load(ctx: &mut Ctx<'_, '_, D2d1>, this: u32, held: Held) -> Result<Result<(), Reply>, End> {
    let held_target = target(ctx.dll(), BEGIN, this)?;
    let bitmap = held_target.place.bitmap().ok_or(unsupported(BEGIN, D2d1Case::UnmeasuredTarget))?;
    let length = calls::span(&super::bitmap::bitmap(ctx.dll(), BEGIN, bitmap)?.image, held.stride).ok_or(unsupported(BEGIN, D2d1Case::UnmeasuredSource))?;
    let bytes = match ctx.read_vec_or_raise(Va::new(held.data), length)? {
        Ok(bytes) => bytes,
        Err(raised) => return Ok(Err(raised)),
    };
    calls::load(&mut super::bitmap::change(ctx, BEGIN, bitmap)?.image, &bytes, held.stride);
    let target = change(ctx, BEGIN, this)?;
    if let Place::Wic { held: slot, .. } = &mut target.place {
        *slot = Some(held);
    }
    target.scene.begin(target.state.tags);
    Ok(Ok(()))
}

/// 描き始めの終わりに、描画の設定の参照を替える。
fn finish(ctx: &mut Ctx<'_, '_, D2d1>, params: Option<[u32; 2]>) -> Result<Reply, End> {
    let calls = params.map(|[new, old]| core::iter::once(Method::add_ref(new)).chain((old != 0).then(|| Method::release(old))).collect());
    match calls {
        Some(calls) => methods(ctx, calls, 0),
        None => Ok(Reply::Return(0)),
    }
}

/// ビットマップの方法が戻った後の続き。
///
/// # 契約
/// - 拒む: 測っていない答えなら `End`
/// - 後: 次の呼び出しか、呼んだ方法の終わり @test(sake::guests d2dwictarget::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Step, u32, &[Vec<u8>]) -> Result<Reply, End>)]
pub(super) fn returned(ctx: &mut Ctx<'_, '_, D2d1>, step: Step, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
    let unmeasured = |api: &'static str| move |Unmeasured| unsupported(api, D2d1Case::UnmeasuredSource);
    match step {
        Step::Beginning { target: this, step, params } => match calls::begun(step, result, contents).map_err(unmeasured(BEGIN))? {
            Begin::Ask(call, step) => ask(ctx, call, Step::Beginning { target: this, step, params }),
            Begin::Load(held) => match load(ctx, this, held)? {
                Ok(()) => finish(ctx, params),
                Err(raised) => Ok(raised),
            },
            Begin::Fail(code) => {
                change(ctx, BEGIN, this)?.record(code);
                finish(ctx, params)
            }
        },
    }
}

/// 描き終えた描画先 `this` がロックを持てば、画素を書き、ロックを返してから `code` を答える。誤りのある一枚も書く (guest/d2dwictarget.golden の unbalanced)。
///
/// # 契約
/// - 拒む: 描画先のポインタでなければ `End`
/// - 後: ロックを持たなければ `None` @test(sake::guests d2dwictarget::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ロックの画素を書き換えた後で止まる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, u32, u32) -> Result<Option<Reply>, End>)]
pub(super) fn end(ctx: &mut Ctx<'_, '_, D2d1>, this: u32, code: u32) -> Result<Option<Reply>, End> {
    let drawn = target(ctx.dll(), END, this)?;
    let Place::Wic { held: Some(held), bitmap, .. } = drawn.place else { return Ok(None) };
    let image = super::bitmap::bitmap(ctx.dll(), END, bitmap)?.image.clone();
    let length = calls::span(&image, held.stride).ok_or(unsupported(END, D2d1Case::UnmeasuredSource))?;
    let mut bytes = match ctx.read_vec_or_raise(Va::new(held.data), length)? {
        Ok(bytes) => bytes,
        Err(raised) => return Ok(Some(raised)),
    };
    calls::store(&image, &mut bytes, held.stride);
    if let Err(raised) = ctx.write_or_raise(Va::new(held.data), &bytes)? {
        return Ok(Some(raised));
    }
    if let Place::Wic { held: slot, .. } = &mut change(ctx, END, this)?.place {
        *slot = None;
    }
    methods(ctx, vec![Method::release(held.lock), Method::release(held.lock)], code).map(Some)
}
