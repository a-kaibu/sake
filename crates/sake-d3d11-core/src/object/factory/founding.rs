//! CreateDXGIFactory・CreateDXGIFactory1。
//!
//! 実機 (guest/dxgifirst.golden): CreateDXGIFactory の工場は IDXGIFactory1 に答えない。

use sake_save::Save;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::object::Kind;
use crate::object::describing::Described;
use crate::object::making::{Making, Which};
use crate::object::unknown::counting::{ported_face, wanted_iid};
use crate::watches::Watches;

/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;

/// 工場を作るための頼み。
#[derive(Debug)]
pub enum Marking {
    /// 工場を作ったことを記録する (後のモジュールの一覧が見る)。答えは 0。
    Mark,
    /// 工場の面を見せる。
    Show(Making),
}

impl Ask for Marking {
    type Reply = u32;
}

/// 工場を作る途中。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Founding {
    /// 記録を待つ。
    Marked {
        /// CreateDXGIFactory1 か。
        first: bool,
        /// 望む IID の番地。
        iid: u32,
        /// 出力先。
        out: u32,
    },
    /// 面の番地を待つ。
    Shown(u32),
}

/// 一歩。
type Made = Result<Step<Marking, Founding>, Halt>;

/// 記録の後、望む IID の面を持つ工場を作る。答える面が無ければ工場を作らず NULL を書く。
fn shown(mut view: Described<'_>, first: bool, (wanted, out): (Va, Va)) -> Made {
    let name = wanted_iid(&mut view.guest, wanted)?;
    let kind = Kind::Factory { first, watches: Watches::default() };
    let answer = ported_face(kind.shape(false), name)?;
    let Some(face) = answer else {
        view.guest.write(out, &0u32.to_le_bytes())?;
        return Ok(Step::Done(Answer::new(E_NOINTERFACE)));
    };
    let which = Which::New { kind: Box::new(kind), parents: Vec::new(), held: Vec::new() };
    Ok(Step::Ask(Marking::Show(Making { which, face, then: None }), Founding::Shown(out.get())))
}

/// 続ける。
fn resumed(mut view: Described<'_>, next: Founding, address: u32) -> Made {
    match next {
        Founding::Marked { first, iid, out } => shown(view, first, (Va::new(iid), Va::new(out))),
        Founding::Shown(out) => {
            view.guest.write(Va::new(out), &address.to_le_bytes())?;
            Ok(Step::Done(Answer::new(0)))
        }
    }
}

/// 工場を作る操作。
macro_rules! founding {
    ($($(#[$doc:meta])* $name:ident = $first:expr;)*) => {$(
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = (Va, Va);
            type State<'a> = Described<'a>;
            type Ask = Marking;
            type Next = Founding;

            fn start(_: Described<'_>, (iid, out): Self::Args) -> Made {
                Ok(Step::Ask(Marking::Mark, Founding::Marked { first: $first, iid: iid.get(), out: out.get() }))
            }

            fn resume(view: Described<'_>, next: Founding, address: u32) -> Made {
                resumed(view, next, address)
            }
        }
    )*};
}

founding! {
    /// CreateDXGIFactory — IDXGIFactory1 に答えない工場。
    ///
    /// # 契約
    /// - 拒む: 測っていない IID、書けない出力先
    /// - 後: 答える面があれば参照 1 で S_OK、無ければ E_NOINTERFACE で NULL を書く @test(sake_d3d11_core::object::factory::tests::only_the_first_factory_answers_the_first) @test(sake::guests dxgifirst::the_default_host_matches_windows)
    CreateDxgiFactory = false;
    /// CreateDXGIFactory1。
    ///
    /// # 契約
    /// - 拒む: 測っていない IID、書けない出力先
    /// - 後: 答える面があれば参照 1 で S_OK、無ければ E_NOINTERFACE で NULL を書く @test(sake_d3d11_core::object::factory::tests::only_the_first_factory_answers_the_first) @test(sake::guests dxgifirst::the_default_host_matches_windows)
    CreateDxgiFactory1 = true;
}
