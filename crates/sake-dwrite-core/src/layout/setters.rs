//! 範囲の書式を変える方法と、持つオブジェクトを渡す方法。参照の足し引きは殻で、[`Touch`] で一つずつ頼む。

use core::marker::PhantomData;

use sake_save::Save;
use sake_winapi::guest::Va;
use sake_winapi::portable::{PortableArgs, WordOut};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::calls::{Layouts, layout, not_object};
use super::grips::{Grip, gripped};
use super::state::Style;
use crate::spans::{Extent, Requested};
use sake_winapi::args::ComObject;

pub mod calls;
#[cfg(test)]
mod tests;

/// S_OK。
const S_OK: u32 = 0;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;

/// 参照の足し引きの一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Touch {
    /// 書体の集まりの参照を一つ足す。
    Hold(u32),
    /// 書体の集まりの参照を一つ減らす。
    Let(u32),
    /// ゲストのオブジェクトの AddRef を呼ぶ。
    AddRef(u32),
    /// ゲストのオブジェクトの Release を呼ぶ。
    Release(u32),
}

impl Ask for Touch {
    /// 殻が返す数。方法は使わない。
    type Reply = u32;
}

/// 参照を足し引きした後の答え方。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Finish {
    /// この値を返す。
    Answer(u32),
    /// 集まり `collection` を `out` へ、NULL でない `range` へ同じ書式の範囲を書いて S_OK。
    Collection {
        /// 出力先。
        out: WordOut,
        /// 書体の集まり。
        collection: u32,
        /// 範囲の出力先。
        range: Va,
        /// 同じ書式の範囲の初めと長さ。
        extent: [u32; 2],
    },
}

/// 残りの参照の足し引きと、その後の答え方。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Plan {
    /// 残り (後ろから頼む)。
    touches: Vec<Touch>,
    /// 頼み終えた後。
    finish: Finish,
}

impl Plan {
    /// `touches` を並びの順に頼んでから `finish` で答える。
    ///
    /// # 契約
    /// - 後: 並びの順に一つずつ取り出せる @test(tests::the_references_follow_the_styles)
    #[must_use]
    pub fn new(mut touches: Vec<Touch>, finish: Finish) -> Self {
        touches.reverse();
        Self { touches, finish }
    }

    /// 参照を変えずに `value` を返す。
    #[must_use]
    pub const fn answer(value: u32) -> Self {
        Self { touches: Vec::new(), finish: Finish::Answer(value) }
    }
}

/// 一つの方法が何を頼むか。
pub trait Sets {
    /// 引数の組。
    type Args: PortableArgs;

    /// 引数を確かめ、状態を変えて、頼む参照と答え方を決める。
    ///
    /// # Errors
    /// 扱わない使い方。触れられない番地。
    fn plan(layouts: &mut Layouts<'_>, args: Self::Args) -> Result<Plan, Halt>;
}

/// `M` の方法。
pub struct Touching<M>(PhantomData<M>);

impl<M: Sets> Operation for Touching<M> {
    type Args = M::Args;
    type State<'a> = Layouts<'a>;
    type Ask = Touch;
    type Next = Plan;

    fn start(mut layouts: Layouts<'_>, args: M::Args) -> Result<Step<Touch, Plan>, Halt> {
        let plan = M::plan(&mut layouts, args)?;
        advanced(layouts, plan)
    }

    fn resume(layouts: Layouts<'_>, plan: Plan, _: u32) -> Result<Step<Touch, Plan>, Halt> {
        advanced(layouts, plan)
    }
}

/// 次の参照を頼む。無ければ答える。
fn advanced(mut layouts: Layouts<'_>, mut plan: Plan) -> Result<Step<Touch, Plan>, Halt> {
    if let Some(touch) = plan.touches.pop() {
        return Ok(Step::Ask(touch, plan));
    }
    let value = match plan.finish {
        Finish::Answer(value) => value,
        Finish::Collection { out, collection, range, extent } => {
            layouts.guest.write(out.at(), &out.encoded(collection))?;
            extent_written(&mut layouts, range, extent)?;
            S_OK
        }
    };
    Ok(Step::Done(Answer::new(value)))
}

/// NULL でない `range` へ範囲の初めと長さを書く。
pub(crate) fn extent_written(layouts: &mut Layouts<'_>, range: Va, extent: [u32; 2]) -> Result<(), Halt> {
    if range.get() == 0 {
        return Ok(());
    }
    let bytes: Vec<u8> = extent.iter().flat_map(|word| word.to_le_bytes()).collect();
    layouts.guest.write(range, &bytes)
}

/// 書式の範囲の参照が `before` から `after` に変わるときの足し引き: 集まりを足し、集まりを減らし、ゲストの AddRef、Release の順。
///
/// # 契約
/// - 後: 増えた参照は足す頼みに、無くなった参照は減らす頼みになり、同じものは何も頼まない @test(tests::only_the_difference_is_asked) @test(sake::guests dwlayheld::the_default_host_matches_windows)
#[must_use]
pub fn differences(before: &[Grip], after: &[Grip]) -> Vec<Touch> {
    let (gained, lost) = (super::grips::gained(before, after), super::grips::gained(after, before));
    let mut touches = Vec::new();
    for grip in &gained {
        if let Grip::Collection(collection) = grip {
            touches.push(Touch::Hold(*collection));
        }
    }
    for grip in &lost {
        if let Grip::Collection(collection) = grip {
            touches.push(Touch::Let(*collection));
        }
    }
    for grip in &gained {
        if let Grip::Guest(object) = grip {
            touches.push(Touch::AddRef(*object));
        }
    }
    for grip in &lost {
        if let Grip::Guest(object) = grip {
            touches.push(Touch::Release(*object));
        }
    }
    touches
}

/// レイアウト `this` の範囲 `words` の書式を `change` で変える。`accepted` は値を受けるか。
///
/// # 契約
/// - 拒む: レイアウトでないポインタは扱わない使い方
/// - 後: 受けない値と、初めと長さの和が 32 ビットに収まらない範囲は E_INVALIDARG。他は範囲の書式だけを変え、参照の差を頼んで S_OK。文字列の外の範囲も受ける @test(tests::the_references_follow_the_styles) @test(sake::guests dwrange::the_default_host_matches_windows)
pub(crate) fn styled(layouts: &mut Layouts<'_>, this: ComObject, [first, length]: [u32; 2], accepted: bool, change: impl Fn(&mut Style)) -> Result<Plan, Halt> {
    layout(layouts, this)?;
    let Some(extent) = Extent::new(Requested { first, length }).filter(|_| accepted) else { return Ok(Plan::answer(E_INVALIDARG)) };
    let layout = layouts.table.layout_mut(this).ok_or_else(not_object)?;
    let before = gripped(layout);
    layout.parted |= layout.styles.change(extent, change);
    let after = gripped(layout);
    Ok(Plan::new(differences(&before, &after), Finish::Answer(S_OK)))
}
