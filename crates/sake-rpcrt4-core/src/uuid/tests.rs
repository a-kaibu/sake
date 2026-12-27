//! 関数の列を、16 バイトの UUID と文字列の小さなモデルと比べる。

use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;
use sake_ordered::BTreeMap;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Operation, Step};

use super::*;

/// UUID、文字列の出力先、文字列のブロック、状態の出力先。
const ID: u32 = 0x100;
const OUT: u32 = 0x200;
const BLOCK: u32 = 0x300;
const STATUS: u32 = 0x400;

/// 全ての番地が 0 で読み書きできるゲスト。
fn memory() -> BTreeMap<u32, u8> {
    (0x100..0x500).map(|at| (at, 0)).collect()
}

/// `memory` を持つゲスト。
fn guest(memory: &mut BTreeMap<u32, u8>) -> Guest<'_> {
    Guest::new(memory, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1)))
}

/// `at` からの `count` バイト。
fn bytes(memory: &BTreeMap<u32, u8>, at: u32, count: u32) -> Vec<u8> {
    (at..at.saturating_add(count)).filter_map(|at| memory.get(&at).copied()).collect()
}

/// `at` に `value` を置く。
fn put(memory: &mut BTreeMap<u32, u8>, at: u32, value: &[u8]) {
    memory.extend((at..).zip(value.iter().copied()));
}

/// 頼みの後の一手が `Done` でなければ失敗にする。
fn done<A: core::fmt::Debug, N: core::fmt::Debug>(step: Result<Step<A, N>, sake_winapi::step::Halt>) -> Result<Answer, TestCaseError> {
    match step {
        Ok(Step::Done(answer)) => Ok(answer),
        other => Err(TestCaseError::fail(format!("{other:?}"))),
    }
}

/// 頼みの一手が `Ask` でなければ失敗にする。
fn asked<A: core::fmt::Debug, N: core::fmt::Debug>(step: Result<Step<A, N>, sake_winapi::step::Halt>) -> Result<(A, N), TestCaseError> {
    match step {
        Ok(Step::Ask(ask, next)) => Ok((ask, next)),
        other => Err(TestCaseError::fail(format!("{other:?}"))),
    }
}

proptest! {
    /// 文字列にしてから読むと元の UUID。A はコードページ、W は UTF-16。大文字でも同じ。
    #[test]
    fn printed_uuids_parse_back(id in any::<[u8; 16]>(), upper in any::<bool>(), wide in any::<bool>()) {
        let mut memory = memory();
        put(&mut memory, ID, &id);
        let mut uuids = Uuids::default();
        let state = text::Printing { guest: guest(&mut memory), uuids: &mut uuids };
        let args = (Va::new(ID), Va::new(OUT));
        let (ask, next) = if wide { asked(ToStringW::start(state, args))? } else { asked(ToStringA::start(state, args))? };
        prop_assert!(ask.first);
        let state = text::Printing { guest: guest(&mut memory), uuids: &mut uuids };
        let answer = if wide { done(ToStringW::resume(state, next, Some(BLOCK)))? } else { done(ToStringA::resume(state, next, Some(BLOCK)))? };
        prop_assert_eq!(answer, Answer::new(RPC_S_OK));
        prop_assert_eq!(bytes(&memory, OUT, 4), BLOCK.to_le_bytes());
        let stride: u32 = if wide { 2 } else { 1 };
        prop_assert_eq!(ask.size, stride.saturating_mul(37));
        if upper {
            for at in (0..36_u32).map(|i| BLOCK.saturating_add(i.saturating_mul(stride))) {
                let byte = memory.get(&at).copied().map(|byte| byte.to_ascii_uppercase());
                memory.extend(byte.map(|byte| (at, byte)));
            }
        }
        put(&mut memory, ID, &[0; 16]);
        if wide {
            prop_assert_eq!(uuid_from_string_w(guest(&mut memory), (Va::new(BLOCK), Va::new(ID))), Ok(Answer::new(RPC_S_OK)));
        } else {
            let state = text::Narrow { guest: guest(&mut memory), uuids: &mut uuids, code_page: CodePage::Western };
            let (ask, next) = asked(FromStringA::start(state, (Va::new(BLOCK), Va::new(ID))))?;
            prop_assert!(!ask.first);
            let state = text::Narrow { guest: guest(&mut memory), uuids: &mut uuids, code_page: CodePage::Western };
            prop_assert_eq!(done(FromStringA::resume(state, next, ()))?, Answer::new(RPC_S_OK));
        }
        prop_assert_eq!(bytes(&memory, ID, 16), id);
    }

    /// 一字余るか欠けた文字列は、何も書かずに RPC_S_INVALID_STRING_UUID。
    #[test]
    fn wide_strings_parse_back(text in "[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}", change in 0_usize..3) {
        let mut memory = memory();
        let changed = match change {
            0 => format!("{text}0"),
            1 => text.chars().skip(1).collect(),
            _ => text.clone(),
        };
        let units: Vec<u8> = changed.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
        put(&mut memory, BLOCK, &units);
        put(&mut memory, ID, &[0xaa; 16]);
        let answer = uuid_from_string_w(guest(&mut memory), (Va::new(BLOCK), Va::new(ID)));
        prop_assert_eq!(answer, Ok(Answer::new(if change == 2 { RPC_S_OK } else { RPC_S_INVALID_STRING_UUID })));
        prop_assert_eq!(bytes(&memory, ID, 16) == [0xaa; 16], change != 2);
    }

    /// UuidEqual は 16 バイトが同じときだけ 1。
    #[test]
    fn equality_follows_the_bytes(left in prop_oneof![Just([0_u8; 16]), any::<[u8; 16]>()], same in any::<bool>(), other in any::<[u8; 16]>()) {
        let right = if same { left } else { other };
        let mut memory = memory();
        put(&mut memory, ID, &left);
        put(&mut memory, BLOCK, &right);
        let answer = uuid_equal(guest(&mut memory), (Va::new(ID), Va::new(BLOCK), Va::new(STATUS)));
        prop_assert_eq!(answer, Ok(Answer::new(u32::from(left == right))));
        prop_assert_eq!(bytes(&memory, STATUS, 4), RPC_S_OK.to_le_bytes());
    }

    /// UuidCreateNil と NULL は 0 の UUID で、UuidIsNil は 0 の UUID だけに 1。
    #[test]
    fn nil_is_written_and_recognised(junk in any::<[u8; 16]>(), id in prop_oneof![Just([0_u8; 16]), any::<[u8; 16]>()]) {
        let mut memory = memory();
        put(&mut memory, ID, &junk);
        prop_assert_eq!(uuid_create_nil(guest(&mut memory), (Va::new(ID),)), Ok(Answer::new(RPC_S_OK)));
        prop_assert_eq!(bytes(&memory, ID, 16), [0; 16]);
        put(&mut memory, BLOCK, &id);
        prop_assert_eq!(uuid_is_nil(guest(&mut memory), (Va::new(BLOCK), Va::new(STATUS))), Ok(Answer::new(u32::from(id == [0; 16]))));
        prop_assert_eq!(uuid_is_nil(guest(&mut memory), (Va::new(0), Va::new(STATUS))), Ok(Answer::new(1)));
    }

    /// 初期化を頼むのは初めの呼び出しだけで、ノードは変わらず、時刻は呼ぶごとに増える。
    #[test]
    fn sequential_uuids_keep_the_node_and_grow(seed in any::<[u8; 16]>(), now in 0_u64..u64::MAX / 2, steps in 1_usize..8) {
        let mut memory = memory();
        let mut uuids = Uuids::default();
        let mut last: Option<(u64, Vec<u8>)> = None;
        for step in 0..steps {
            let state = create::Clocked { guest: guest(&mut memory), uuids: &mut uuids, now };
            let answer = match CreateSequential::start(state, (Va::new(ID),)) {
                Ok(Step::Ask(ask, next)) => {
                    prop_assert!(step == 0 && ask.first);
                    let state = create::Clocked { guest: guest(&mut memory), uuids: &mut uuids, now };
                    done(CreateSequential::resume(state, next, seed))?
                }
                other => {
                    prop_assert!(step > 0);
                    done(other)?
                }
            };
            prop_assert_eq!(answer, Answer::new(RPC_S_UUID_LOCAL_ONLY));
            let made = bytes(&memory, ID, 16);
            let Some((time, rest)) = made.split_first_chunk::<8>() else { return Err(TestCaseError::fail("短い UUID")) };
            let low = u64::from_le_bytes(*time);
            if let Some((ticks, node)) = &last {
                prop_assert!(low > *ticks);
                prop_assert_eq!(rest, node.as_slice());
            }
            last = Some((low, rest.to_vec()));
        }
    }

    /// 放すのは NULL でないブロックだけで、ブロックでなければ止める。変数はどちらでも NULL になる。
    #[test]
    fn freeing_clears_the_variable(block in prop_oneof![Just(0_u32), 1_u32..], ours in any::<bool>()) {
        let mut memory = memory();
        put(&mut memory, OUT, &block.to_le_bytes());
        let step = StringFree::start(guest(&mut memory), (Va::new(OUT),));
        if block == 0 {
            prop_assert_eq!(done(step)?, Answer::new(RPC_S_OK));
        } else {
            let (ask, next) = asked(step)?;
            prop_assert_eq!(ask.block, block);
            let after = StringFree::resume(guest(&mut memory), next, ours);
            if ours {
                prop_assert_eq!(done(after)?, Answer::new(RPC_S_OK));
            } else {
                prop_assert!(after.is_err());
                return Ok(());
            }
        }
        prop_assert_eq!(bytes(&memory, OUT, 4), [0; 4]);
    }

    /// UuidCreate は貰った GUID を書き、初期化しない。
    #[test]
    fn create_writes_the_fresh_guid(id in any::<[u8; 16]>()) {
        let mut memory = memory();
        let (ask, next) = asked(UuidCreate::start(guest(&mut memory), (Va::new(ID),)))?;
        prop_assert!(!ask.first);
        prop_assert_eq!(done(UuidCreate::resume(guest(&mut memory), next, id))?, Answer::new(RPC_S_OK));
        prop_assert_eq!(bytes(&memory, ID, 16), id);
    }
}
