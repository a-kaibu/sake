//! 参照を足し引きしてから答える方法の形。足し引きは殻で、[`Touch`] で一つずつ頼む。

use core::marker::PhantomData;

use sake_save::Save;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::{PortableArgs, WordOut};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

#[cfg(test)]
pub(crate) mod tests;

/// S_OK。
const S_OK: u32 = 0;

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
    /// ポインタ `value` を `out` へ、NULL でない `range` へ同じ書式の範囲を書いて S_OK。
    Written {
        /// 出力先。
        out: WordOut,
        /// 渡すポインタ。
        value: u32,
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

/// 方法が借りる状態が、呼び出し元のメモリを貸す。
pub trait Lent<'a> {
    /// 呼び出し元のメモリ。
    fn guest(&mut self) -> &mut Guest<'a>;
}

/// 一つの方法が何を頼むか。
pub trait Sets {
    /// 借りる状態。
    type State<'a>: Lent<'a>;
    /// 引数の組。
    type Args: PortableArgs;

    /// 引数を確かめ、状態を変えて、頼む参照と答え方を決める。
    ///
    /// # Errors
    /// 扱わない使い方。触れられない番地。
    fn plan(state: &mut Self::State<'_>, args: Self::Args) -> Result<Plan, Halt>;
}

/// `M` の方法。
pub struct Touching<M>(PhantomData<M>);

impl<M: Sets> Operation for Touching<M> {
    type Args = M::Args;
    type State<'a> = M::State<'a>;
    type Ask = Touch;
    type Next = Plan;

    fn start(mut state: M::State<'_>, args: M::Args) -> Result<Step<Touch, Plan>, Halt> {
        let plan = M::plan(&mut state, args)?;
        advanced(state, plan)
    }

    fn resume(state: M::State<'_>, plan: Plan, _: u32) -> Result<Step<Touch, Plan>, Halt> {
        advanced(state, plan)
    }
}

/// 次の参照を頼む。無ければ答える。
fn advanced<'a>(mut state: impl Lent<'a>, mut plan: Plan) -> Result<Step<Touch, Plan>, Halt> {
    if let Some(touch) = plan.touches.pop() {
        return Ok(Step::Ask(touch, plan));
    }
    let value = match plan.finish {
        Finish::Answer(value) => value,
        Finish::Written { out, value, range, extent } => {
            state.guest().write(out.at(), &out.encoded(value))?;
            extent_written(state.guest(), range, extent)?;
            S_OK
        }
    };
    Ok(Step::Done(Answer::new(value)))
}

/// NULL でない `range` へ範囲の初めと長さを書く。
pub(crate) fn extent_written(guest: &mut Guest<'_>, range: Va, extent: [u32; 2]) -> Result<(), Halt> {
    if range.get() == 0 {
        return Ok(());
    }
    let bytes: Vec<u8> = extent.iter().flat_map(|word| word.to_le_bytes()).collect();
    guest.write(range, &bytes)
}

/// 一つの方法の型と、その頼み方。
macro_rules! method {
    ($(#[$doc:meta])* $name:ident<$state:ident>($args:ty) = $plan:ident) => {
        $(#[$doc])*
        pub enum $name {}

        impl crate::touching::Sets for $name {
            type State<'a> = $state<'a>;
            type Args = $args;

            fn plan(state: &mut $state<'_>, args: $args) -> Result<crate::touching::Plan, sake_winapi::step::Halt> {
                $plan(state, args)
            }
        }
    };
}
pub(crate) use method;
