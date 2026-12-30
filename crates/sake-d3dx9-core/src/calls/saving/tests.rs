//! 保存の性質。

use proptest::prelude::*;
use sake_cpu::Cpu;
use sake_ordered::BTreeMap;
use sake_winapi::args::{ComObject, Flags};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Argument, Returned};
use sake_winapi::step::{Answer, Operation, Step};

use super::*;

const SURFACE: u32 = 0x100;
const METHODS: u32 = 0x200;
const CODE: u32 = 0xA000;
const LOCKED: u32 = 0x1000;
const OUT: u32 = 0x3000;
/// D3DFMT_A8R8G8B8 と D3DXIFF_DDS。
const A8R8G8B8: u32 = 21;
const DDS: u32 = 4;

fn world() -> BTreeMap<u32, u8> {
    let mut memory: BTreeMap<u32, u8> = (LOCKED..LOCKED.saturating_add(0x400)).map(|at| (at, 0x5A)).collect();
    memory.extend((SURFACE..).zip(METHODS.to_le_bytes()));
    for number in 0..24u32 {
        let at = METHODS.saturating_add(number.saturating_mul(4));
        memory.extend((at..).zip(CODE.saturating_add(number).to_le_bytes()));
    }
    memory
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn a_surface_is_locked_saved_and_released(width in 1u32..8, height in 1u32..8) {
        let mut memory = world();
        let mut cpu = Cpu::new(0);
        let args = (Va::new(OUT), Flags(DDS), ComObject(SURFACE), Va::new(0), Va::new(0));
        let mut step = SaveSurface::start(Math { guest: Guest::sole(&mut memory), cpu: Some(&mut cpu) }, args);
        let mut calls = Vec::new();
        let mut written = 0;
        let answer = loop {
            let Ok(current) = step else { return Err(TestCaseError::fail("止まった")) };
            let (need, next) = match current {
                Step::Done(answer) => break answer,
                Step::Ask(need, next) => (need, next),
            };
            let mut reply = Returned { value: 0, blocks: Vec::new() };
            match need {
                Need::Call(invoke) => {
                    let number = invoke.target.saturating_sub(CODE);
                    calls.push(number);
                    reply.blocks = invoke.args.iter().filter_map(|arg| if let Argument::Block(block) = arg { Some(block.clone()) } else { None }).collect();
                    let words: Vec<u32> = match number {
                        12 => vec![A8R8G8B8, 1, 0, 1, 0, 0, width, height],
                        13 => vec![width.saturating_mul(4), LOCKED],
                        _ => Vec::new(),
                    };
                    if let Some(first) = reply.blocks.first_mut().filter(|_| !words.is_empty()) {
                        *first = words.iter().flat_map(|word| word.to_le_bytes()).collect();
                    }
                }
                Need::Note(_) => {}
                Need::Fill { out, bytes } => {
                    prop_assert_eq!(out, Va::new(OUT));
                    written = bytes.len();
                }
                Need::Take(_) | Need::Return(_) | Need::Face(_) | Need::Discard(_) | Need::Blob(_) | Need::Report(_) | Need::Read(_) | Need::Resource { .. } => {
                    return Err(TestCaseError::fail("保存に要らない頼み"));
                }
            }
            step = SaveSurface::resume(Math { guest: Guest::sole(&mut memory), cpu: Some(&mut cpu) }, next, reply);
        };
        prop_assert_eq!(answer, Answer::new(0));
        prop_assert_eq!(calls, vec![12, 13, 1, 12, 14, 2]);
        let pixels = usize::try_from(width.saturating_mul(height).saturating_mul(4)).unwrap_or(0);
        prop_assert_eq!(written, pixels.saturating_add(128));
    }

    #[test]
    fn a_missing_object_is_refused(out in 1u32.., file in 0u32..2) {
        let mut memory = world();
        let none = SaveTexture::start(Math { guest: Guest::sole(&mut memory), cpu: None }, (Va::new(out), Flags(file), ComObject(0), Va::new(0)));
        prop_assert!(matches!(none, Ok(Step::Done(answer)) if answer == Answer::new(INVALIDCALL)));
        let asked = SaveTexture::start(Math { guest: Guest::sole(&mut memory), cpu: None }, (Va::new(out), Flags(DDS), ComObject(SURFACE), Va::new(0)));
        let Ok(Step::Ask(Need::Call(invoke), next)) = asked else { return Err(TestCaseError::fail("GetType を呼ばない")) };
        prop_assert_eq!(invoke.target, CODE.saturating_add(10));
        let other = SaveTexture::resume(Math { guest: Guest::sole(&mut memory), cpu: None }, next, Returned { value: 5, blocks: Vec::new() });
        let stopped = other.is_err();
        prop_assert!(stopped);
    }
}
