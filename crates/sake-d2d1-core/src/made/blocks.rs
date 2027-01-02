//! 工場が描画の状態を作る方法と、工場の他の方法。

use sake_save::Save;
use sake_vector::real::Real;
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::Invoke;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::{Building, S_OK, Shape, Shaper};
use crate::cases::D2d1Case;
use crate::drawing::{given, put, refused, words};
use crate::handing::{Counted, Owed, call};
use crate::canvases::PLAIN_STATE;
use crate::cases::E_INVALIDARG;
use crate::state::Block;

#[cfg(test)]
mod tests;

/// 画面の 1 インチの点の数。
const DPI: i32 = 96;

/// `this` が工場であることを確かめる。
fn factory(shaper: &Shaper<'_>, this: ComObject) -> Result<(), Halt> {
    if shaper.factories.is_factory(this.0) { Ok(()) } else { Err(refused(D2d1Case::NotObject)) }
}

/// ID2D1Factory::ReloadSystemMetrics。
///
/// # 契約
/// - 拒む: 工場でない
/// - 後: S_OK (画面の 1 インチの点の数は変わらない) @test(sake_d2d1_core::made::blocks::tests::the_factory_reports_its_dots) @test(sake::guests d2dfact::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒む場合。
pub fn reload_system_metrics(shaper: Shaper<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    factory(&shaper, this)?;
    Ok(Answer::new(S_OK))
}

/// ID2D1Factory::GetDesktopDpi。
///
/// # 契約
/// - 拒む: 工場でないか、NULL の出力先
/// - 後: 横と縦の 1 インチの点の数 (96) を順に書く @test(sake_d2d1_core::made::blocks::tests::the_factory_reports_its_dots) @test(sake::guests d2dfact::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒む場合と、書けないメモリ。
pub fn get_desktop_dpi(mut shaper: Shaper<'_>, (this, across, down): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    factory(&shaper, this)?;
    given(&[across, down])?;
    for out in [across, down] {
        put(&mut shaper.guest, out, &[Real::from_int(DPI).bits()])?;
    }
    Ok(Answer::new(S_OK))
}

/// 描画の状態を作る方法の頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Blocking {
    /// 区画を作る。
    Build(Building),
    /// 描画の設定の方法を呼ぶ。
    Call(Invoke),
}

impl Ask for Blocking {
    type Reply = u32;
}

/// 作った後の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Blocked {
    /// ポインタを書いて、持つ設定の AddRef を呼ぶ。
    Placing {
        /// 出力先の番地。
        out: u32,
        /// 持つ描画の設定 (無ければ 0)。
        params: u32,
    },
    /// AddRef を呼んだ。
    Counted(Owed),
}

type Blocks = Result<Step<Blocking, Blocked>, Halt>;

/// 残りの方法を呼ぶ。
fn counting(guest: &mut Guest<'_>, owed: Vec<Counted>) -> Blocks {
    Ok(match call(guest, owed)? {
        Step::Ask(invoke, next) => Step::Ask(Blocking::Call(invoke), Blocked::Counted(next)),
        Step::Done(answer) => Step::Done(answer),
    })
}

/// 控え `block` と描画の設定 `text` を持つ物を作って、`out` に置く頼み。
const fn build(factory: ComObject, (block, text): (Block, Va), out: Va) -> Step<Blocking, Blocked> {
    let building = Building { factory: factory.0, shape: Shape::Block(block, text.get()) };
    Step::Ask(Blocking::Build(building), Blocked::Placing { out: out.get(), params: text.get() })
}

/// 描画の混ぜ方と長さの単位の最後の番号。
const LAST_MODES: [u32; 2] = [4, 1];

/// ID2D1Factory1::CreateDrawingStateBlock。
pub struct CreateDrawingStateBlock1;

impl Operation for CreateDrawingStateBlock1 {
    type Args = (ComObject, Va, Va, Va);
    type State<'a> = Shaper<'a>;
    type Ask = Blocking;
    type Next = Blocked;

    /// # 契約
    /// - 拒む: [`CreateDrawingStateBlock`] と同じ
    /// - 後: 知らない混ぜ方か長さの単位は NULL を置いて E_INVALIDARG。他は記述 1 の控えを作る @test(sake_d2d1_core::made::blocks::tests::a_block1_refuses_unknown_modes) @test(sake::guests d2dbounds::the_default_host_matches_windows)
    fn start(mut shaper: Shaper<'_>, (this, description, text, out): Self::Args) -> Blocks {
        let block = if description.get() == 0 { Block::of(PLAIN_STATE) } else { Block::read(words::<14>(&mut shaper.guest, description)?) };
        factory(&shaper, this)?;
        given(&[out])?;
        let [blend, unit] = block.modes;
        let [last_blend, last_unit] = LAST_MODES;
        if blend > last_blend || unit > last_unit {
            put(&mut shaper.guest, out, &[0])?;
            return Ok(Step::Done(Answer::new(E_INVALIDARG)));
        }
        Ok(build(this, (block, text), out))
    }

    fn resume(shaper: Shaper<'_>, next: Blocked, address: u32) -> Blocks {
        CreateDrawingStateBlock::resume(shaper, next, address)
    }
}

/// ID2D1Factory::CreateDrawingStateBlock。
pub struct CreateDrawingStateBlock;

impl Operation for CreateDrawingStateBlock {
    type Args = (ComObject, Va, Va, Va);
    type State<'a> = Shaper<'a>;
    type Ask = Blocking;
    type Next = Blocked;

    /// # 契約
    /// - 拒む: 工場でないか、NULL の出力先
    /// - 後: 記述の値 (どの値でも) を持つ描画の状態を作って S_OK。記述が NULL なら、滑らかさと印が 0 で単位行列。文字の描き方を渡せば持って、参照を一つ足す @test(sake_d2d1_core::made::blocks::tests::a_block_keeps_what_it_reads) @test(sake::guests d2dfact::the_default_host_matches_windows) @test(sake::guests d2dstateparams::the_default_host_matches_windows)
    fn start(mut shaper: Shaper<'_>, (this, description, text, out): Self::Args) -> Blocks {
        let state = if description.get() == 0 { PLAIN_STATE } else { words::<12>(&mut shaper.guest, description)? };
        factory(&shaper, this)?;
        given(&[out])?;
        Ok(build(this, (Block::of(state), text), out))
    }

    fn resume(mut shaper: Shaper<'_>, next: Blocked, address: u32) -> Blocks {
        match next {
            Blocked::Placing { out, params } => {
                put(&mut shaper.guest, Va::new(out), &[address])?;
                let owed = if params == 0 { Vec::new() } else { vec![Counted { object: params, add: true }] };
                counting(&mut shaper.guest, owed)
            }
            Blocked::Counted(owed) => counting(&mut shaper.guest, owed.rest),
        }
    }
}
