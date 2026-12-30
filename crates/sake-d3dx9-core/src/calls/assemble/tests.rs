//! D3DXCreateBuffer と D3DXAssembleShader の性質。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{DataLength, Flags};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::Returned;
use sake_winapi::step::{Answer, Operation, Step};

use super::*;

/// 出力先。
const OUT: u32 = 0x1000;
/// 文を置く番地。
const TEXT: u32 = 0x2000;

fn reply(value: u32) -> Returned {
    Returned { value, blocks: Vec::new() }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn a_buffer_is_written_out_unless_the_heap_is_full(size in any::<u32>(), made in prop_oneof![Just(0u32), 1u32..]) {
        let mut memory: BTreeMap<u32, u8> = (OUT..OUT.saturating_add(4)).map(|at| (at, 0)).collect();
        let mut assembled = false;
        let none = CreateBuffer::start(Buffers { guest: Guest::sole(&mut memory), assembled: &mut assembled }, (DataLength(size), Va::new(0)));
        prop_assert!(matches!(none, Ok(Step::Done(answer)) if answer == Answer::new(INVALIDCALL)));
        let Ok(Step::Ask(Need::Blob(asked), next)) = CreateBuffer::start(Buffers { guest: Guest::sole(&mut memory), assembled: &mut assembled }, (DataLength(size), Va::new(OUT))) else {
            return Err(TestCaseError::fail("バッファを頼まない"));
        };
        prop_assert_eq!(asked, size);
        let done = CreateBuffer::resume(Buffers { guest: Guest::sole(&mut memory), assembled: &mut assembled }, next, reply(made));
        let wanted = if made == 0 { Answer::fail(WinError::NOT_ENOUGH_MEMORY, OUT_OF_MEMORY) } else { Answer::new(S_OK) };
        prop_assert!(matches!(done, Ok(Step::Done(answer)) if answer == wanted));
        let [written] = Guest::sole(&mut memory).words(Va::new(OUT)).expect("読める番地");
        prop_assert_eq!(written, made);
    }

    #[test]
    fn the_first_assembly_clears_the_last_error(minor in 1u32..4) {
        let text = format!("ps.1.0\nmov r0, c{minor}\n");
        let mut memory: BTreeMap<u32, u8> = (TEXT..).zip(text.bytes()).collect();
        let mut assembled = false;
        let length = DataLength(u32::try_from(text.len()).expect("収まる"));
        let args = (Va::new(TEXT), length, Va::new(0), Va::new(0), Flags(0), Va::new(0), Va::new(0));
        for first in [true, false] {
            let mut step = AssembleShader::start(Buffers { guest: Guest::sole(&mut memory), assembled: &mut assembled }, args).expect("組み立てる");
            let mut filled = 0u32;
            let answer = loop {
                match step {
                    Step::Done(answer) => break answer,
                    Step::Ask(need, next) => {
                        let fills = matches!(need, Need::Fill { .. });
                        prop_assert!(fills);
                        filled = filled.saturating_add(1);
                        step = AssembleShader::resume(Buffers { guest: Guest::sole(&mut memory), assembled: &mut assembled }, next, reply(0)).expect("続き");
                    }
                }
            };
            prop_assert_eq!(filled, 2);
            prop_assert_eq!(answer.value, S_OK);
            prop_assert_eq!(answer.error, first.then_some(WinError::SUCCESS));
        }
    }
}
