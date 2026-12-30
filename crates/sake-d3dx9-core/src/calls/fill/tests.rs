//! D3DXFillTexture の性質。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Argument, Returned};
use sake_winapi::step::{Answer, Operation, Step};

use super::*;

/// テクスチャと面と、仮想関数の表。
const TEXTURE: u32 = 0x100;
const SURFACE: u32 = 0x200;
const TABLE: u32 = 0x300;
/// ロックした面と、色の置き場。
const BITS: u32 = 0x1000;
const COLORS: u32 = 0x2000;
/// ゲストの関数。
const FUNCTION: u32 = 0x9000;

fn words(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|value| value.to_le_bytes()).collect()
}

fn memory() -> BTreeMap<u32, u8> {
    let mut memory: BTreeMap<u32, u8> = (BITS..BITS.saturating_add(0x400)).chain(COLORS..COLORS.saturating_add(0x100)).map(|at| (at, 0)).collect();
    for object in [TEXTURE, SURFACE] {
        memory.extend((object..).zip(TABLE.to_le_bytes()));
    }
    // 番号 n の仮想関数の番地は n。
    memory.extend((TABLE..).zip((0u32..32).flat_map(u32::to_le_bytes)));
    memory
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(16))]

    #[test]
    fn every_pixel_is_asked_for_and_written(width in 1u32..5, height in 1u32..5, levels in 1u32..3) {
        let mut memory = memory();
        let none = FillTexture::start(Guest::sole(&mut memory), (ComObject(0), Va::new(FUNCTION), Va::new(0)));
        prop_assert!(matches!(none, Ok(Step::Done(answer)) if answer == Answer::new(0x8876_086C)));
        let mut step = FillTexture::start(Guest::sole(&mut memory), (ComObject(TEXTURE), Va::new(FUNCTION), Va::new(7))).expect("始まる");
        // D3DSURFACE_DESC: 形式は語 0、幅と高さは語 6 と 7。
        let desc = words(&[21, 0, 0, 0, 0, 0, width, height]);
        let (mut asked, mut reported, mut returned) = (0u32, 0u32, Vec::new());
        let answer = loop {
            let (need, next) = match step {
                Step::Done(answer) => break answer,
                Step::Ask(need, next) => (need, next),
            };
            let mut reply = Returned { value: 0, blocks: Vec::new() };
            let invoke = match need {
                Need::Take(room) => {
                    prop_assert_eq!(room, width.saturating_mul(16));
                    reply.value = COLORS;
                    None
                }
                Need::Return(block) => {
                    returned.push(block);
                    None
                }
                Need::Report(reporting) => {
                    prop_assert_eq!(reporting.error, Some(WinError::MOD_NOT_FOUND.number()));
                    reported = reported.saturating_add(1);
                    Some(reporting.invoke)
                }
                Need::Call(invoke) => Some(invoke),
                Need::Face(_) | Need::Discard(_) | Need::Blob(_) | Need::Fill { .. } | Need::Read(_) | Need::Resource { .. } | Need::Note(_) => return Err(TestCaseError::fail("塗りに要らない頼み")),
            };
            if let Some(invoke) = invoke {
                if invoke.target == FUNCTION {
                    asked = asked.saturating_add(1);
                    let Some(&Argument::Value(out)) = invoke.args.first() else { return Err(TestCaseError::fail("色の置き場が無い")) };
                    Guest::sole(&mut memory).write(Va::new(out), &words(&[1.0f32.to_bits(); 4])).expect("書ける番地");
                } else {
                    let surface = invoke.args.first() == Some(&Argument::Value(SURFACE));
                    match (surface, invoke.target) {
                        (false, GET_LEVEL_COUNT) => reply.value = levels,
                        (false, GET_LEVEL_DESC) | (true, GET_DESC) => reply.blocks = vec![desc.clone()],
                        (false, GET_SURFACE_LEVEL) => reply.blocks = vec![words(&[SURFACE])],
                        (true, LOCK_RECT) => reply.blocks = vec![words(&[width.saturating_mul(4), BITS])],
                        _ => {}
                    }
                }
            }
            step = FillTexture::resume(Guest::sole(&mut memory), next, reply).expect("続き");
        };
        prop_assert_eq!(answer, Answer::new(0));
        prop_assert_eq!(asked, width.saturating_mul(height).saturating_mul(levels));
        prop_assert_eq!(reported, levels);
        prop_assert_eq!(returned, vec![COLORS]);
        let last = BITS.saturating_add(width.saturating_mul(height).saturating_mul(4)).saturating_sub(4);
        let [pixel] = Guest::sole(&mut memory).words(Va::new(last)).expect("読める番地");
        prop_assert_eq!(pixel, u32::MAX);
    }
}
