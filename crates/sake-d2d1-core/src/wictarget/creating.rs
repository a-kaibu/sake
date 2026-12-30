//! ID2D1Factory::CreateWicBitmapRenderTarget。ビットマップの方法を呼び終えてから、描画先を作る。

use sake_save::Save;
use sake_vector::form::{self, DPI, Format, LARGEST};
use sake_vector::real::Real;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::invoke::{Argument, Invoke, Returned, Slot};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::{Asked, Call, Create, Creating, Job, created};
use crate::cases::{D2d1Case, E_INVALIDARG};
use crate::drawing::{given, put, refused, words};
use crate::made::{S_OK, Shaper};

#[cfg(test)]
mod tests;

/// D2D1_RENDER_TARGET_TYPE_HARDWARE。WIC の描画先は作れない。
const HARDWARE: u32 = 2;
/// WICBitmapLockRead と WICBitmapLockWrite。
const LOCK_BOTH: u32 = 3;

/// 作る描画先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Drawn {
    /// 呼んだ工場と WIC のビットマップ。
    pub job: Job,
    /// ビットマップの画素の形式。
    pub format: Format,
    /// 一インチの点の数。
    pub dots: [Real; 2],
    /// 幅と高さ。
    pub pixels: [u32; 2],
}

/// 作る途中の頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wicking {
    /// ビットマップの方法を呼ぶ。
    Call(Invoke),
    /// 描画先を作る。答えの値は描画先のポインタ。
    Make(Drawn),
}

impl Ask for Wicking {
    type Reply = Returned;
}

/// 頼みの後の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Wicked {
    /// 方法の戻りを待つ。
    Calling(Creating),
    /// 作った描画先を書く。
    Making {
        /// 出力先。
        out: u32,
    },
}

type Stepped = Result<Step<Wicking, Wicked>, Halt>;

/// 呼び出し `call` をゲストの関数の呼び出しにする。
fn invoke(shaper: &mut Shaper<'_>, call: Call) -> Result<Invoke, Halt> {
    let out = || Argument::Block(vec![0; 4]);
    let (object, slot, rest) = match call {
        Call::AddRef(object) => (object, Slot::ADD_REF, Vec::new()),
        Call::Release(object) => (object, Slot::RELEASE, Vec::new()),
        Call::Size(source) => (source, Slot(3), vec![out(), out()]),
        Call::Format(source) => (source, Slot(4), vec![Argument::Block(vec![0; 16])]),
        Call::Lock { bitmap, size: [width, height] } => {
            let whole = [0, 0, width, height].iter().flat_map(|word: &u32| word.to_le_bytes()).collect();
            (bitmap, Slot(8), vec![Argument::Block(whole), Argument::Value(LOCK_BOTH), out()])
        }
        Call::Data(lock) => (lock, Slot(5), vec![out(), out()]),
        Call::Stride(lock) => (lock, Slot(4), vec![out()]),
    };
    Invoke::method(&mut shaper.guest, ComObject(object), slot, rest)
}

/// 方法を呼び、戻ったら `step` を続ける。
fn calling(shaper: &mut Shaper<'_>, call: Call, step: Creating) -> Stepped {
    Ok(Step::Ask(Wicking::Call(invoke(shaper, call)?), Wicked::Calling(step)))
}

/// NULL を書いて `code` を答える。
fn failed(shaper: &mut Shaper<'_>, out: u32, code: u32) -> Stepped {
    put(&mut shaper.guest, Va::new(out), &[0])?;
    Ok(Step::Done(Answer::new(code)))
}

/// ID2D1Factory::CreateWicBitmapRenderTarget。
pub struct CreateWicRenderTarget;

impl Operation for CreateWicRenderTarget {
    type Args = (ComObject, ComObject, Va, Va);
    type State<'a> = Shaper<'a>;
    type Ask = Wicking;
    type Next = Wicked;

    /// # 契約
    /// - 拒む: 工場でないか、NULL の番地
    /// - 後: 記述の番号の誤りは NULL を書いた E_INVALIDARG。他はビットマップの AddRef から呼ぶ @test(sake_d2d1_core::wictarget::creating::tests::a_target_is_made_after_the_calls) @test(sake::guests d2dwictarget::the_default_host_matches_windows)
    fn start(mut shaper: Shaper<'_>, (this, source, properties, out): Self::Args) -> Stepped {
        if !shaper.factories.is_factory(this.0) {
            return Err(refused(D2d1Case::NotObject));
        }
        given(&[Va::new(source.0), properties, out])?;
        let [kind, code, alpha, across, down, usage, level] = words::<7>(&mut shaper.guest, properties)?;
        if kind == HARDWARE || !form::known_window(form::Window { kind, usage, level, present: 0 }) {
            return failed(&mut shaper, out.get(), E_INVALIDARG);
        }
        let dots = form::dots([across, down].map(Real::from_bits), [DPI; 2]);
        let job = Job { factory: this.0, source: source.0, out: out.get(), kind, asked: Asked { code, alpha }, dots };
        calling(&mut shaper, Call::AddRef(job.source), Creating::Added(job))
    }

    /// # 契約
    /// - 拒む: 測っていない戻り (`UnmeasuredSource`) と、大き過ぎるビットマップ (`HugeImage`)
    /// - 後: 実機の順の次の呼び出しか、描画先を作る頼み。作った描画先を書いて S_OK @test(sake_d2d1_core::wictarget::creating::tests::a_target_is_made_after_the_calls)
    fn resume(mut shaper: Shaper<'_>, next: Wicked, returned: Returned) -> Stepped {
        let step = match next {
            Wicked::Calling(step) => step,
            Wicked::Making { out } => {
                put(&mut shaper.guest, Va::new(out), &[returned.value])?;
                return Ok(Step::Done(Answer::new(S_OK)));
            }
        };
        match created(step, returned.value, &returned.blocks).map_err(|_| refused(D2d1Case::UnmeasuredSource))? {
            Create::Ask(call, step) => calling(&mut shaper, call, step),
            Create::Make(job, format, dots, pixels) => {
                if pixels.iter().any(|side| *side > LARGEST) {
                    return Err(refused(D2d1Case::HugeImage));
                }
                Ok(Step::Ask(Wicking::Make(Drawn { job, format, dots, pixels }), Wicked::Making { out: job.out }))
            }
            Create::Fail(job, code) => failed(&mut shaper, job.out, code),
        }
    }
}
