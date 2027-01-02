use proptest::prelude::*;
use sake_gdi32_core::dc::Hgdi;
use sake_winapi::args::FromArg as _;
use sake_winapi::portable::PointerList;
use sake_ordered::BTreeMap;
use sake_winapi::args::{DataLength, GlBits};
use sake_winapi::guest::Guest;
use sake_winapi::step::{Operation, Step};

use super::{Borrowed, Buffers, Layers, Multiple, Surfaced, Surfacing, Swap, Turn};
use crate::driver::Driver;
use crate::driver::calls::Wgl;
use crate::driver::tests::{thread, window};
use crate::frame::cells::Cells;
use crate::format::{self, Number};
use crate::held::ContextHandle;
use crate::hint::HintRect;
use crate::surface::Aim;

fn wgl<'a>(driver: &'a mut Driver, memory: &'a mut BTreeMap<u32, u8>, loaded: bool) -> Wgl<'a> {
    Wgl { driver, thread: thread(1), exact: false, loaded, guest: Guest::sole(memory) }
}

/// 二枚の面の形式で今の文脈を持つウィンドウ。
fn double(size: sake_geom::Size<u32>) -> (Driver, Aim) {
    let number = (1..64).find(|index| Number::new(*index).is_some_and(|number| {
        let format = number.format();
        format.draws_to_window() && matches!(format.buffers, format::Buffers::Double)
    }));
    let (mut driver, aim) = (Driver::default(), window(size));
    driver.set(aim, number.unwrap()).unwrap();
    let context = ContextHandle(driver.create(aim).unwrap().value);
    driver.make_current(thread(1), Hgdi(5), aim, context).unwrap();
    (driver, aim)
}

/// 頼みに、`aim` の DC と、番号の行を持つ描く先として答える。答えと、書かれた行の数を返す。
fn drive<T>(driver: &mut Driver, memory: &mut BTreeMap<u32, u8>, aim: Aim, loaded: bool, args: T::Args) -> (u32, bool, Vec<usize>)
where
    T: Operation<Ask = Surfacing, Next = Turn> + for<'a> Operation<State<'a> = Wgl<'a>>,
{
    let mut written = Vec::new();
    let mut step = T::start(wgl(driver, memory, loaded), args).unwrap();
    loop {
        match step {
            Step::Done(answer) => return (answer.value, answer.error.is_some(), written),
            Step::Ask(asked, next) => {
                let reply = match asked {
                    Surfacing::Aim(dc) => Surfaced::Aim((dc.0 != 0).then_some(aim).or(Some(Aim::NotDc))),
                    Surfacing::Read { rows, .. } => Surfaced::Rows(rows.map(|y| vec![y; 8]).collect()),
                    Surfacing::Write { rows, .. } => {
                        written.push(rows.rows().len());
                        Surfaced::Written(rows.pixels)
                    }
                    Surfacing::Fail(_) => Surfaced::Written(Vec::new()),
                    Surfacing::Cells { format, .. } => Surfaced::Cells(Cells::new(format, false, &[])),
                };
                step = T::resume(wgl(driver, memory, loaded), next, reply).unwrap();
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]
    /// 裏の面のあるウィンドウは全面を書き、知らせがあればその行だけを書く。DC でないハンドルは何も書かず失敗する。
    #[test]
    fn a_swap_writes_the_back_plane(width in 1..6_u32, height in 1..6_u32, hinted in any::<bool>()) {
        let (mut driver, aim) = double(sake_geom::Size { width, height });
        let mut memory = BTreeMap::new();
        if hinted {
            driver.hint(thread(1), HintRect { x: 0, y: 0, width: 1, height: 1 });
        }
        let (value, failed, written) = drive::<Swap<Buffers>>(&mut driver, &mut memory, aim, true, (Hgdi(5),));
        prop_assert_eq!((value, failed), (1, false));
        prop_assert_eq!(written, vec![if hinted { 1 } else { crate::number::index(height) }]);
        let (value, failed, written) = drive::<Swap<Layers>>(&mut driver, &mut memory, aim, true, (Hgdi(0), GlBits(1)));
        prop_assert_eq!((value, failed, written), (0, false, Vec::new()));
    }

    /// gdi32 の SwapBuffers は、opengl32 が載っていなければ終えた後に状態を捨てる。
    #[test]
    fn a_borrowed_swap_unloads(loaded in any::<bool>()) {
        let (mut driver, aim) = double(sake_geom::Size { width: 2, height: 2 });
        let mut memory = BTreeMap::new();
        let (value, ..) = drive::<Swap<Borrowed>>(&mut driver, &mut memory, aim, loaded, (Hgdi(5),));
        prop_assert_eq!(value, 1);
        prop_assert_eq!(driver.is_current(thread(1)), loaded);
    }

    /// wglSwapMultipleBuffers は成功した番目のビットを返し、16 を超える数は読まずに失敗する。
    #[test]
    fn many_swaps_answer_in_bits(valid in prop::collection::vec(any::<bool>(), 0..16), over in 17..64_u32) {
        let (mut driver, aim) = double(sake_geom::Size { width: 2, height: 2 });
        let mut memory = BTreeMap::new();
        for (index, valid) in (0_u32..).zip(&valid) {
            let pair = [u32::from(*valid).wrapping_mul(5).to_le_bytes(), 1_u32.to_le_bytes()].concat();
            memory.extend((0x100_u32.saturating_add(index.saturating_mul(8))..).zip(pair));
        }
        let count = u32::try_from(valid.len()).unwrap();
        let (value, failed, _) = drive::<Swap<Multiple>>(&mut driver, &mut memory, aim, true, (DataLength(count), PointerList::from_arg(0x100)));
        let bits = (0..).zip(&valid).filter(|(_, valid)| **valid).fold(0_u32, |bits, (index, _)| bits | 1_u32.unbounded_shl(index));
        prop_assert_eq!(value, bits);
        prop_assert!(!failed || valid.contains(&false));
        let (value, failed, written) = drive::<Swap<Multiple>>(&mut driver, &mut memory, aim, true, (DataLength(over), PointerList::from_arg(0x100)));
        prop_assert_eq!((value, failed, written), (0, true, Vec::new()));
    }
}
