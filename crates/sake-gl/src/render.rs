//! 今の文脈への呼び出し ([`Order`]) の道: リストに取っておくか、行う。描く先の面の要るものは、面の頼み ([`Surfacing`]) を出しながら
//! 進める。呼んだリストは積み場に置いて順に行う。

use std::rc::Rc;

use sake_save::Save;
use sake_winapi::step::{Halt, Step};

use crate::names::Primitive;
use crate::cases::GlCase;
use crate::context::Context;
use crate::driver::calls::Wgl;
use crate::driver::surfacing::{Surfaced, Surfacing};
use crate::error::GlError;
use crate::memory::Places;
use crate::order::Order;
use crate::shared::Shared;
use crate::texture::Target;

pub mod calls;
mod job;
mod pixels;
mod surface;
#[cfg(test)]
mod tests;

use job::Job;
pub use surface::Active;

/// 呼び出しを止める訳と、訳に付ける関数の名前。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refusal {
    /// 関数の名前。
    pub api: &'static str,
    /// 止める訳。
    pub halt: Halt,
}

/// 訳 `halt` に関数の名前 `api` を付ける。
const fn refusal(api: &'static str, halt: Halt) -> Refusal {
    Refusal { api, halt }
}

/// 一手の結果。
pub type Stepped = Result<Step<Surfacing, Rendering>, Refusal>;

/// 行っている呼び出しの続き。
#[derive(Clone, Debug, Save)]
pub struct Rendering {
    /// 行う呼び出しの並びの積み場。
    stack: Vec<Level>,
    /// 面を使っている呼び出し。
    active: Option<Active>,
}

/// 呼び出しの並びと、次の番目。
#[derive(Clone, Debug, Save)]
struct Level {
    orders: Rc<[Order]>,
    at: u32,
    /// 呼んだリストか (終えたら戻る)。
    list: bool,
}

impl Level {
    fn once(order: Order) -> Level {
        Level { orders: Rc::from([order]), at: 0, list: false }
    }
}

/// 呼び出し `order` を、作っているリストに取っておき、すぐ行うものなら行う。文脈が無ければ何もしない。
///
/// # Errors
///
/// 扱わない使い方。
///
/// # 契約
/// - 後: 値の無い関数の答え。取っておくだけの呼び出しは何も変えない @test(sake::guests glset::the_default_host_matches_windows) @test(sake::guests gllist::the_default_host_matches_windows)
pub fn submit(state: Wgl<'_>, order: Order) -> Stepped {
    // GDI Generic は、2.x で足された合わせ方と面を知らない。
    let unknown = !state.exact && matches!(&order, Order::Set(command) if command.is_modern());
    let order = if unknown { Order::Raise(GlError::InvalidEnum) } else { order };
    let Some(order) = state.driver.current_state(state.thread).and_then(|(context, _)| context.keep(order)) else { return Ok(done()) };
    advance(state, Rendering { stack: vec![Level::once(order)], active: None })
}

/// 呼び出しの並び `orders` を順に、[`submit`] したのと同じに行う。文脈が無ければ何もしない。
///
/// # Errors
///
/// 扱わない使い方。
///
/// # 契約
/// - 後: 作っているリストには順に取っておく @test(run_is_the_same_as_submitting_each) @test(sake::guests gluquad::the_default_host_matches_windows)
pub fn run(state: Wgl<'_>, orders: Vec<Order>) -> Stepped {
    let Some((context, _)) = state.driver.current_state(state.thread) else { return Ok(done()) };
    let kept: Vec<Order> = orders.into_iter().filter_map(|order| context.keep(order)).collect();
    advance(state, Rendering { stack: vec![Level { orders: kept.into(), at: 0, list: false }], active: None })
}

/// 仕事 `job` を、リストに取っておかずに行う。
fn direct(state: Wgl<'_>, job: Job) -> Stepped {
    let Some((context, shared)) = state.driver.current_state(state.thread) else { return Ok(done()) };
    let Some(job) = job.check(context, shared)? else { return Ok(done()) };
    Ok(match surface::begin(&state, job) {
        Some((ask, active)) => Step::Ask(ask, Rendering { stack: Vec::new(), active: Some(active) }),
        None => done(),
    })
}

/// 面の頼みが済んだ。
///
/// # Errors
///
/// 扱わない使い方と、読み書きできない番地。
pub fn resume(mut state: Wgl<'_>, mut rendering: Rendering, replied: Surfaced) -> Stepped {
    let Some(active) = rendering.active.take() else { return advance(state, rendering) };
    match surface::resume(&mut state, active, replied)? {
        Some((ask, active)) => Ok(Step::Ask(ask, Rendering { active: Some(active), ..rendering })),
        None => advance(state, rendering),
    }
}

const fn done() -> Step<Surfacing, Rendering> {
    Step::Done(sake_winapi::step::Answer::new(0))
}

/// 積み場の呼び出しを、面の頼みが要るまで順に行う。
fn advance(mut state: Wgl<'_>, mut rendering: Rendering) -> Stepped {
    while let Some(level) = rendering.stack.last_mut() {
        let Some(order) = level.orders.get(crate::number::index(level.at)).cloned() else {
            if level.list && let Some((context, _)) = state.driver.current_state(state.thread) {
                context.leave_list();
            }
            rendering.stack.pop();
            continue;
        };
        level.at = level.at.saturating_add(1);
        if let Some(job) = perform(&mut state, &mut rendering.stack, order)?
            && let Some((ask, active)) = surface::begin(&state, job)
        {
            return Ok(Step::Ask(ask, Rendering { active: Some(active), ..rendering }));
        }
    }
    Ok(done())
}

/// 命令を持たないプログラムでは描けない呼び出しか、画素の画像をプログラムに通す呼び出しか。
const fn unrun(order: &Order, shapes: bool) -> bool {
    match order {
        Order::Rectangle(_) | Order::End | Order::Batch(..) => !shapes,
        Order::RasterAt(_) | Order::CopyPixels(..) | Order::DrawPixels(..) | Order::DrawBits(..) => true,
        Order::Set(_) | Order::Clear(_) | Order::Accum(..) | Order::Blit(_) | Order::Stipple(_) | Order::PixelMap(..) | Order::LoadTexture(..) | Order::PutTexture(..) | Order::ColorTable(..) | Order::ColorSubTable(..)
        | Order::CopyTexture(..) | Order::CopyTexturePart(..) | Order::Prioritize(..) | Order::ListBase(_) | Order::Call(_) | Order::Calls(_) | Order::Refuse(_) | Order::Raise(_) | Order::UseProgram(_) | Order::Uniform(_) | Order::Mipmap(_) => false,
    }
}

/// 画像を受け取る呼び出しの関数の名前。
const fn image_api(order: &Order) -> &'static str {
    match order {
        Order::LoadTexture(new, ..) => match new.target { Target::Line => "glTexImage1D", Target::Plane => "glTexImage2D" },
        Order::PutTexture(old, ..) => match old.target { Target::Line => "glTexSubImage1D", Target::Plane => "glTexSubImage2D" },
        Order::ColorSubTable(..) => "glColorSubTableEXT",
        Order::Mipmap(_) => "glGenerateMipmap",
        Order::ColorTable(..) | Order::Set(_) | Order::Stipple(_) | Order::PixelMap(..) | Order::Prioritize(..) | Order::UseProgram(_) | Order::Uniform(_) | Order::ListBase(_) | Order::Raise(_) | Order::Refuse(_) | Order::RasterAt(_)
        | Order::Rectangle(_) | Order::End | Order::Batch(..) | Order::Clear(_) | Order::Accum(..) | Order::CopyPixels(..) | Order::Blit(_) | Order::DrawPixels(..) | Order::DrawBits(..) | Order::CopyTexture(..)
        | Order::CopyTexturePart(..) | Order::Call(_) | Order::Calls(_) => "glColorTableEXT",
    }
}

/// 形を描くとき、型の違う標本の変数が別の単位を指すか。指していなければ GL_INVALID_OPERATION を残して偽。
fn sampled_apart(context: &mut Context, shared: &Shared) -> bool {
    let clash = context.samplers_clash(shared);
    if clash {
        context.record(GlError::InvalidOperation);
    }
    !clash
}

/// 呼び出し `order` を行う。面を使うものは仕事にして返す。
fn perform(state: &mut Wgl<'_>, stack: &mut Vec<Level>, order: Order) -> Result<Option<Job>, Refusal> {
    let Some((context, shared)) = state.driver.current_state(state.thread) else { return Ok(None) };
    let primitive = if let Order::Batch(primitive, _) = &order { Primitive::new(*primitive) } else { context.drawing };
    if context.program != 0 && unrun(&order, context.draws_shapes(shared, primitive)) {
        return Err(refusal("glEnd", Halt::Refused(GlCase::ProgramDraw.into())));
    }
    match order {
        Order::Set(_) | Order::Stipple(_) | Order::PixelMap(..) | Order::Prioritize(..) | Order::UseProgram(_) | Order::Uniform(_) | Order::ListBase(_) | Order::Calls(Err(_)) | Order::Raise(_) | Order::Refuse(_) => {
            context.apply_order(shared, &order);
        }
        Order::LoadTexture(..) | Order::PutTexture(..) | Order::Mipmap(_) | Order::ColorTable(..) | Order::ColorSubTable(..) => {
            context.apply_image(shared, &order).map_err(|halt| refusal(image_api(&order), halt))?;
        }
        Order::Batch(primitive, commands) => {
            if checked(context, |_| Ok(())).is_some() {
                context.run(shared, &crate::command::Command::Begin(primitive));
                for command in &commands {
                    context.run(shared, command);
                }
                context.matrices.modelview.analyse();
                return Ok(Job::shape(context).filter(|_| sampled_apart(context, shared)));
            }
        }
        Order::End => {
            context.matrices.modelview.analyse();
            return Ok(Job::shape(context).filter(|_| sampled_apart(context, shared)));
        }
        Order::Call(name) => {
            // 一番外の呼び出しが始まったときの基を覚える。
            context.calling_base();
            if let Some(orders) = context.enter_list(shared, name) {
                stack.push(Level { orders, at: 0, list: true });
            }
        }
        Order::Calls(Ok(names)) => {
            let base = context.calling_base();
            let calls: Vec<Order> = names.iter().map(|name| Order::Call(Places::bytes(base).at(*name))).collect();
            stack.push(Level { orders: calls.into(), at: 0, list: false });
        }
        drawn @ (Order::RasterAt(_) | Order::Rectangle(_) | Order::Clear(_) | Order::Accum(..) | Order::CopyPixels(..) | Order::Blit(_) | Order::DrawPixels(..) | Order::DrawBits(..) | Order::CopyTexture(..) | Order::CopyTexturePart(..)) => {
            if matches!(drawn, Order::Rectangle(_)) && !sampled_apart(context, shared) {
                return Ok(None);
            }
            // 互換パックは描く呼び出しのたびに行列の形を数える。
            context.matrices.modelview.analyse();
            return match Job::new(drawn) {
                Some(job) => job.check(context, shared),
                None => Ok(None),
            };
        }
    }
    Ok(None)
}

/// glBegin と glEnd の外で `check` を行う。誤りは文脈に残して `None`。
fn checked<T>(context: &mut Context, check: impl FnOnce(&mut Context) -> Result<T, GlError>) -> Option<T> {
    match context.outside().and_then(|()| check(context)) {
        Ok(answer) => Some(answer),
        Err(error) => {
            context.record(error);
            None
        }
    }
}
