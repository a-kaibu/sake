use proptest::prelude::*;

use super::{Origin, Reporter, Validator};
use crate::common::D3D_OK;

/// E_FAIL。
const FAILED: u32 = 0x8000_4005;

/// 一つの呼び出し。
#[derive(Clone, Debug)]
enum Call {
    Begin,
    Instruction(Vec<u32>),
    End,
}

/// 検査器の段階の、小さな模型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Model {
    Fresh,
    Idle,
    Begun,
    Open { ended: bool },
    Aborted,
    Broken,
}

/// 版の語 (在る版と無い版)・終わりの語・命令の語が混ざる呼び出し。
fn call() -> impl Strategy<Value = Call> {
    let words = prop_oneof![
        Just(vec![0xFFFF_0101u32]),
        Just(vec![0xFFFF_0105]),
        Just(vec![0xFFFF]),
        Just(vec![0x0000_0001, 0x800F_0000, 0x90E4_0000]),
        prop::collection::vec(any::<u32>(), 0..3),
    ];
    prop_oneof![Just(Call::Begin), words.prop_map(Call::Instruction), Just(Call::End)]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 呼び出しの列の答えは段階の模型に従う: 順の違う呼び出しは報告か失敗になり、扱わないのは模型の許す所だけ。
    #[test]
    fn calls_follow_the_stages(calls in prop::collection::vec(call(), 0..12)) {
        let mut validator = Validator::new();
        let mut model = Model::Fresh;
        for call in calls {
            match call {
                Call::Begin => match model {
                    Model::Begun | Model::Open { .. } => prop_assert!(validator.begin().is_none()),
                    Model::Fresh | Model::Idle => {
                        prop_assert_eq!(validator.begin(), Some((Vec::new(), D3D_OK)));
                        model = Model::Begun;
                    }
                    Model::Aborted => {
                        let answered = validator.begin().map(|(reports, value)| (reports.iter().map(|report| report.id).collect::<Vec<_>>(), value));
                        prop_assert_eq!(answered, Some((vec![0xEB], FAILED)));
                    }
                    Model::Broken => prop_assert_eq!(validator.begin(), Some((Vec::new(), FAILED))),
                },
                Call::Instruction(words) => {
                    let answer = validator.instruction(Origin { file: 1, line: 2 }, &words);
                    match model {
                        Model::Fresh | Model::Broken => {
                            prop_assert_eq!(answer, Some((Vec::new(), FAILED)));
                            model = Model::Broken;
                        }
                        Model::Aborted => prop_assert_eq!(answer, Some((Vec::new(), FAILED))),
                        Model::Idle | Model::Open { ended: true } => prop_assert!(answer.is_none()),
                        Model::Begun => match answer {
                            None => {}
                            Some((_, value)) => model = if value == D3D_OK { Model::Open { ended: false } } else { Model::Aborted },
                        },
                        Model::Open { ended: false } if words == [0xFFFF] => {
                            prop_assert_eq!(answer, Some((Vec::new(), D3D_OK)));
                            model = Model::Open { ended: true };
                        }
                        Model::Open { ended: false } => match answer {
                            // 測っていない命令。呼び出し元は止まる。
                            None => return Ok(()),
                            Some((_, value)) => if value != D3D_OK { model = Model::Aborted },
                        },
                    }
                }
                Call::End => match model {
                    Model::Broken | Model::Aborted => prop_assert_eq!(validator.end(), Some((Vec::new(), FAILED))),
                    Model::Fresh | Model::Idle | Model::Begun => prop_assert!(validator.end().is_none()),
                    Model::Open { ended: false } => {
                        prop_assert_eq!(validator.end().map(|(reports, value)| (reports.len(), value)), Some((1, FAILED)));
                        model = Model::Aborted;
                    }
                    Model::Open { ended: true } => match validator.end() {
                        None => return Ok(()),
                        Some(_) => model = Model::Idle,
                    },
                },
            }
        }
    }
}

/// Begin は覚えた報告の関数を変えない。
#[test]
fn the_report_function_is_remembered() {
    let mut validator = Validator::new();
    validator.report_to(Reporter { report: 0x40_1000, context: 7 });
    assert!(validator.begin().is_some());
    assert_eq!((validator.reporter().report, validator.reporter().context), (0x40_1000, 7));
}
