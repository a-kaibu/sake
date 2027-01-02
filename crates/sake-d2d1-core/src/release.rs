//! IUnknown::Release。参照が 0 になった物は、持っていた参照を返して消える。
//!
//! 返す参照をたどる間は物の表だけを読み書きし、区画を空けることと、dxgi の参照と呼んだプログラムの参照を返すことは、
//! たどった順に並べて後でする。

use sake_d3d11_core::lives::Id;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Guest;
use sake_winapi::invoke::{Invoke, Returned};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::cases::D2d1Case;
use crate::drawing::refused;
use crate::handing::{Counted, Owed, call};

mod rebinding;
#[cfg(test)]
mod tests;

pub use rebinding::{Rebinding, SetBitmap, SetInput, Swapping};

/// 装置の上で合わせた描画先でないものが生きている間、まとめて多く持つ装置の参照の数 (guest/d2dnewiid.golden の device.after)。
pub const SHARED_DEVICE_REFS: usize = 2;

/// 消える物が返すもの。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Going {
    /// 参照を一つずつ持つ、同じ表の物。
    pub holds: Vec<u32>,
    /// 装置の参照を分け持つ描画先なら、その装置。
    pub shares: Option<u32>,
    /// 参照を持つ dxgi の物と、持つ参照の数。
    pub outside: Option<(Id, u32)>,
    /// Release を呼ぶ、呼んだプログラムの物。
    pub returns: Vec<u32>,
    /// 返す画素の区画。
    pub block: Option<u32>,
}

/// 参照を一つ減らした後。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Lowered {
    /// 残りの参照の数。
    Left(u32),
    /// 最後の参照だった: 空ける区画。
    Last(Vec<u32>),
}

/// 参照の数を持つ物の表。
pub trait Releasing {
    /// 番地 `at` の物が消えるときに返すもの。
    fn going(&self, at: u32) -> Option<Going>;
    /// 番地 `at` の物の参照を一つ減らす。
    fn lower(&mut self, at: u32) -> Option<Lowered>;
    /// 装置 `device` の参照を分け持つ描画先があるか。
    fn shared(&self, device: u32) -> bool;
}

/// Release の借りる状態。
pub struct Droppings<'a> {
    /// 物の表。
    pub objects: &'a mut dyn Releasing,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// 物の表の外でする後始末。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// 区画を空ける。
    Free(u32),
    /// dxgi の物の参照を一つ返す。
    Return(Id),
    /// 呼んだプログラムのメモリの区画を返す。
    Vacate(u32),
}

/// 一回の Release の結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cascade {
    /// 呼んだ物の残りの参照の数。
    pub left: u32,
    /// 並びの順にする後始末。
    pub effects: Vec<Effect>,
    /// 後始末の後で、順に Release を呼ぶ、呼んだプログラムの物。
    pub calls: Vec<u32>,
}

/// `this` の参照を一つ減らし、最後だったなら、区画を空ける後始末を足して、持っていた参照の並びを返す。
fn lowered(objects: &mut dyn Releasing, this: u32, cascade: &mut Cascade) -> Result<(u32, Vec<u32>), Halt> {
    let gone = || refused(D2d1Case::NotObject);
    let going = objects.going(this).ok_or_else(gone)?;
    let faces = match objects.lower(this).ok_or_else(gone)? {
        Lowered::Left(left) => return Ok((left, Vec::new())),
        Lowered::Last(faces) => faces,
    };
    let mut held = going.holds;
    if let Some(device) = going.shares
        && !objects.shared(device)
    {
        held.extend([device; SHARED_DEVICE_REFS]);
    }
    cascade.calls.extend(going.returns);
    cascade.effects.extend(going.block.map(Effect::Vacate));
    cascade.effects.extend(faces.into_iter().map(Effect::Free));
    if let Some((source, refs)) = going.outside {
        cascade.effects.extend((0..refs).map(|_| Effect::Return(source)));
    }
    Ok((0, held))
}

/// 物 `this` の参照を一つ減らし、消える物の持っていた参照を、後に持ったものから順に返す。
///
/// # 契約
/// - 拒む: 物でない
/// - 後: 残りの数と、消えた物の後始末 @test(sake_d2d1_core::release::tests::every_reference_is_returned) @test(sake::guests d2dfact::the_default_host_matches_windows)
///
/// # Errors
///
/// 物でない番地。
pub fn released(objects: &mut dyn Releasing, this: u32) -> Result<Cascade, Halt> {
    let mut cascade = Cascade { left: 0, effects: Vec::new(), calls: Vec::new() };
    let (left, mut returned) = lowered(objects, this, &mut cascade)?;
    cascade.left = left;
    while let Some(held) = returned.pop() {
        returned.extend(lowered(objects, held, &mut cascade)?.1);
    }
    Ok(cascade)
}

/// 物の表の外への頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cleanup {
    /// 後始末をする。
    Discard(Vec<Effect>),
    /// 呼んだプログラムの方法を呼ぶ。
    Call(Invoke),
}

impl Ask for Cleanup {
    type Reply = Returned;
}

type Cleaned = Result<Step<Cleanup, Owed>, Halt>;

/// 残りの方法を呼ぶ。
fn calling(guest: &mut Guest<'_>, owed: Vec<Counted>) -> Cleaned {
    Ok(match call(guest, owed)? {
        Step::Ask(invoke, next) => Step::Ask(Cleanup::Call(invoke), next),
        Step::Done(answer) => Step::Done(answer),
    })
}

/// 参照を一つ返した結果 `cascade` の後始末を頼み、呼んだプログラムの物の Release を呼ぶ。
fn cleaned(cascade: Cascade) -> Cleaned {
    let Cascade { left, effects, calls } = cascade;
    if effects.is_empty() && calls.is_empty() {
        return Ok(Step::Done(Answer::new(left)));
    }
    let owed: Vec<Counted> = calls.into_iter().map(|object| Counted { object, add: false }).collect();
    Ok(Step::Ask(Cleanup::Discard(effects), Owed { rest: owed }))
}

/// IUnknown::Release。
pub struct Release;

impl Operation for Release {
    type Args = (ComObject,);
    type State<'a> = Droppings<'a>;
    type Ask = Cleanup;
    type Next = Owed;

    /// # 契約
    /// - 拒む: Direct2D のオブジェクトでない
    /// - 後: 参照を一つ減らし、減らした後の数。0 になった物は、区画を空け、持っていた参照を返して消える @test(sake_d2d1_core::release::tests::the_last_release_cleans_and_calls) @test(sake::guests d2dfact::the_default_host_matches_windows)
    fn start(droppings: Droppings<'_>, (this,): Self::Args) -> Cleaned {
        cleaned(released(droppings.objects, this.0)?)
    }

    fn resume(mut droppings: Droppings<'_>, next: Owed, _returned: Returned) -> Cleaned {
        calling(&mut droppings.guest, next.rest)
    }
}
