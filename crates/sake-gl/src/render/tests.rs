use proptest::prelude::*;
use sake_gdi32_core::dc::Hgdi;
use sake_mem::guest::Va;
use sake_ordered::BTreeMap;

use super::{Rendering, Stepped, calls, resume, submit};
use crate::command::Command;
use crate::driver::Driver;
use crate::driver::calls::Wgl;
use crate::driver::surfacing::{Surfaced, Surfacing};
use crate::driver::tests::{thread, wgl, window};
use crate::frame::cells::Cells;
use crate::held::ContextHandle;
use crate::list::calls::{end_list, new_list};
use crate::order::{Bitmap, Order};
use crate::view::View;
use sake_winapi::guest::Guest;
use crate::surface::Aim;
use sake_winapi::step::{Operation, Step};

use crate::render::calls::{DrawPixels, Images, ReadPixels};
use sake_winapi::args::{Coord, Extent, GlEnum};

/// GL_COLOR_BUFFER_BIT。
const COLOR: u32 = 0x4000;
/// GL_RGBA と GL_UNSIGNED_BYTE。
const RGBA: u32 = 0x1908;
const BYTES: u32 = 0x1401;

fn view<'a>(driver: &'a mut Driver, memory: &'a mut BTreeMap<u32, u8>) -> View<'a> {
    View { current: driver.current_state(thread(1)), guest: Guest::sole(memory) }
}

/// 単面の形式で今の文脈を持つウィンドウ。
fn single(size: (u32, u32)) -> (Driver, Aim) {
    let (mut driver, aim) = (Driver::default(), window(size));
    driver.set(aim, 1).unwrap();
    let context = ContextHandle(driver.create(aim).unwrap().value);
    driver.make_current(thread(1), Hgdi(5), aim, context).unwrap();
    (driver, aim)
}

/// 描く先の行は番号で、頼みに答えながら終わりまで進める。書いた行を返す。
fn drive(driver: &mut Driver, memory: &mut BTreeMap<u32, u8>, aim: Aim, mut stepped: Result<Step<Surfacing, Rendering>, ()>) -> Vec<(u32, Vec<Vec<u32>>)> {
    let mut written = Vec::new();
    while let Ok(Step::Ask(asked, next)) = stepped {
        let replied = match asked {
            Surfacing::Aim(_) => Surfaced::Aim(Some(aim)),
            Surfacing::Cells { format, .. } => Surfaced::Cells(Cells::new(format, false, &[])),
            Surfacing::Read { rows, .. } => Surfaced::Rows(rows.map(|y| vec![y; 8]).collect()),
            Surfacing::Write { first, rows, .. } => {
                written.push((first, rows));
                Surfaced::Written
            }
            Surfacing::Fail(_) => Surfaced::Written,
        };
        stepped = named(resume(wgl(driver, memory), next, replied));
    }
    assert!(stepped.is_ok());
    written
}

fn named(stepped: Stepped) -> Result<Step<Surfacing, Rendering>, ()> {
    stepped.map_err(drop)
}

fn set(command: Command) -> Order {
    command.into()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]
    /// glClear は前の面の全ての行を書き、呼んだリストの中でも同じ。文脈の無いスレッドは何も尋ねない。
    #[test]
    fn a_clear_writes_every_row(width in 1..6_u32, height in 1..6_u32, listed in any::<bool>()) {
        let (mut driver, aim) = single((width, height));
        let mut memory = BTreeMap::new();
        let clear = set(Command::ClearColor([1.0, 1.0, 1.0, 1.0]));
        drop(submit(wgl(&mut driver, &mut memory), clear));
        let order = if listed {
            new_list(view(&mut driver, &mut memory), (GlEnum(1), GlEnum(0x1300))).unwrap();
            drop(submit(wgl(&mut driver, &mut memory), Order::Clear(COLOR)));
            end_list(view(&mut driver, &mut memory), ()).unwrap();
            Order::Call(1)
        } else {
            Order::Clear(COLOR)
        };
        let stepped = named(submit(wgl(&mut driver, &mut memory), order));
        let written = drive(&mut driver, &mut memory, aim, stepped);
        prop_assert_eq!(written.len(), 1);
        prop_assert_eq!(written[0].1.len(), crate::number::index(height));
        prop_assert!(written[0].1.iter().all(|row| row.iter().all(|pixel| *pixel != 0)));
        let elsewhere = Wgl { thread: thread(2), ..wgl(&mut driver, &mut memory) };
        prop_assert!(matches!(submit(elsewhere, Order::Clear(COLOR)), Ok(Step::Done(_))));
    }

    /// glDrawPixels は画素を書き、glReadPixels は描く先の行を読んでゲストへ書く。glBitmap はラスタの位置を進める。
    #[test]
    fn images_go_both_ways(width in 1..5_i32, height in 1..5_i32, step in 0..3_i16) {
        let (mut driver, aim) = single((8, 8));
        let mut memory: BTreeMap<u32, u8> = (0x1000..0x1100).map(|at| (at, 0xff)).collect();
        let args = (Extent(width), Extent(height), GlEnum(RGBA), GlEnum(BYTES), Va::new(0x1000));
        let stepped = Images::<DrawPixels>::start(wgl(&mut driver, &mut memory), args).map_err(drop);
        let written = drive(&mut driver, &mut memory, aim, stepped);
        prop_assert!(!written.is_empty());
        let bytes: BTreeMap<u32, u8> = (0x2000..0x2100).map(|at| (at, 7)).collect();
        memory.extend(bytes);
        let args = (Coord(0), Coord(0), Extent(width), Extent(height), GlEnum(RGBA), GlEnum(BYTES), Va::new(0x2000));
        let stepped = Images::<ReadPixels>::start(wgl(&mut driver, &mut memory), args).map_err(drop);
        drive(&mut driver, &mut memory, aim, stepped);
        prop_assert!(memory.get(&0x2003).copied() != Some(7));
        let before = driver.current_state(thread(1)).unwrap().0.groups.current.raster;
        let bitmap = Bitmap { size: [width, height], origin: [0.0, 0.0], step: [f32::from(step), 0.0] };
        let stepped = named(calls::bitmap(wgl(&mut driver, &mut memory), bitmap, Va::new(0x1000)).unwrap());
        drive(&mut driver, &mut memory, aim, stepped);
        let after = driver.current_state(thread(1)).unwrap().0.groups.current.raster;
        prop_assert_eq!(after == before, step == 0);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(16))]
    /// 並びをまとめて行うのは、一つずつ行うのと同じ面になる。
    #[test]
    fn run_is_the_same_as_submitting_each(red in 0_u8..=255, width in 1_u32..6, height in 1_u32..6) {
        let color = Command::ClearColor([f32::from(red) / 255.0, 0.0, 0.0, 1.0]);
        let orders = vec![set(color), Order::Clear(COLOR)];
        let mut written = [Vec::new(), Vec::new()];
        for (together, written) in [true, false].into_iter().zip(&mut written) {
            let ((mut driver, aim), mut memory) = (single((width, height)), BTreeMap::new());
            if together {
                let stepped = named(super::run(wgl(&mut driver, &mut memory), orders.clone()));
                written.extend(drive(&mut driver, &mut memory, aim, stepped));
            } else {
                for order in &orders {
                    let stepped = named(submit(wgl(&mut driver, &mut memory), order.clone()));
                    written.extend(drive(&mut driver, &mut memory, aim, stepped));
                }
            }
        }
        let [together, each] = written;
        prop_assert_eq!(together, each);
    }
}
