//! 呼び出しの列を、呼び出しの履歴をそのまま見る模型と突き合わせる。

use proptest::prelude::*;
use sake_winapi::args::Psd;
use sake_winapi::portable::AuthServicesAt;

use sake_winapi::args::Number;
use sake_winapi::guest::Va;

use super::{Answer, CO_E_NOTINITIALIZED, E_INVALIDARG, Request, S_OK, Securing, Security, TOO_LATE, co_initialize_security};

fn requests() -> impl Strategy<Value = Request> {
    let count = prop_oneof![Just(-2), Just(-1), Just(0), Just(2)];
    let capability = prop_oneof![Just(0u32), (0u32..16).prop_map(|bit| 1u32.wrapping_shl(bit)), (0u32..16, 0u32..16).prop_map(|(a, b)| 1u32.wrapping_shl(a) | 1u32.wrapping_shl(b)), any::<u32>()];
    (count, 0u32..9, 0u32..7, capability, proptest::bool::weighted(0.1)).prop_map(|(count, level, impersonation, capabilities, reserved)| Request { count, level, impersonation, capabilities, reserved })
}

/// Windows の表 (guest/comerrs.golden の levels.*・bits.*・pairs.*) を書いた模型。
fn accepted(request: &Request) -> bool {
    let bits: Vec<u32> = (0u32..32).filter(|bit| request.capabilities.checked_shr(*bit).is_some_and(|rest| rest & 1 == 1)).collect();
    let known = bits.iter().all(|bit| [0, 1, 2, 3, 4, 5, 6, 8, 9, 12, 13, 14].contains(bit));
    let secure_refs_ok = request.level != 1 || !bits.contains(&1);
    let access_control_ok = request.level == 1 || !bits.contains(&2);
    let one_cloaking = !(bits.contains(&5) && bits.contains(&6));
    [-1, 0].contains(&request.count) && (0..=6).contains(&request.level) && (1..=4).contains(&request.impersonation) && known && secure_refs_ok && access_control_ok && one_cloaking && !request.reserved
}

/// 操作: 呼び出しか、COM を終えるか。
#[derive(Debug, Clone, Copy)]
enum Op {
    Call(Request),
    End,
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 履歴の中で、終える前に受け付けた呼び出しがあれば TOO_LATE。
    #[test]
    fn follows_history(ops in proptest::collection::vec(prop_oneof![4 => requests().prop_map(Op::Call), 1 => Just(Op::End)], 0..24)) {
        let mut state = Security::default();
        let mut history: Vec<Request> = Vec::new();
        for op in ops {
            match op {
                Op::End => {
                    state.end();
                    history.clear();
                }
                Op::Call(request) => {
                    let set = history.iter().any(accepted);
                    let result = match (accepted(&request), set) {
                        (false, _) => E_INVALIDARG,
                        (true, true) => TOO_LATE,
                        (true, false) => S_OK,
                    };
                    let succeeded = result == S_OK;
                    let last_error = if succeeded && request.capabilities & 8 != 0 {
                        Some(126)
                    } else if history.is_empty() || (succeeded && request.count == 0) {
                        Some(0)
                    } else {
                        None
                    };
                    prop_assert_eq!(state.initialize(request), Answer { result, last_error });
                    history.push(request);
                }
            }
        }
    }
}

/// Windows で測った能力の旗の一つずつの答え (guest/comerrs.golden の bits.*)。
#[test]
fn single_capabilities_match_the_measured_rows() {
    for level in 0..7 {
        let row: String = (0..32)
            .map(|bit: u32| {
                let request = Request { count: -1, level, impersonation: 3, capabilities: 1u32.wrapping_shl(bit), reserved: false };
                if request.valid() { 'o' } else { 'i' }
            })
            .collect();
        let expected = if level == 1 { "oioooooiooiioooiiiiiiiiiiiiiiiii" } else { "ooiooooiooiioooiiiiiiiiiiiiiiiii" };
        assert_eq!(row, expected, "level {level}");
    }
}

/// 全ての段と、能力の旗の全ての二つの組で、模型と同じ。
#[test]
fn every_capability_pair_matches_the_model() {
    for level in 0..8 {
        for first in 0..32 {
            for second in 0..32 {
                let request = Request { count: -1, level, impersonation: 3, capabilities: 1u32.wrapping_shl(first) | 1u32.wrapping_shl(second), reserved: false };
                assert_eq!(request.valid(), accepted(&request), "level {level} bits {first} {second}");
            }
        }
    }
}

proptest! {
    /// 呼び出しは、COM を初期化していなければ何も変えず、していれば [`Security::initialize`] の答え。
    #[test]
    fn the_call_answers_as_the_state(initialized in any::<bool>(), level in 0..8_u32, impersonation in 0..6_u32, capabilities in 0..16_u32, calls in 1..4_usize) {
        let mut security = Security::default();
        let mut model = Security::default();
        for _ in 0..calls {
            let at = Va::new(0);
            let args = (Psd(0), Number(0), AuthServicesAt::narrow(at), at, Number(level), Number(impersonation), at, Number(capabilities), at);
            let answer = co_initialize_security(Securing { security: &mut security, initialized }, args).unwrap();
            if initialized {
                let expected = model.initialize(Request { count: 0, level, impersonation, capabilities, reserved: false });
                prop_assert_eq!((answer.value, answer.error.is_some()), (expected.result, expected.last_error.is_some()));
            } else {
                prop_assert_eq!(answer.value, CO_E_NOTINITIALIZED);
            }
            prop_assert_eq!(security, model);
        }
    }
}
