//! 反映の性質: 翻訳したシェーダーを反映すると、宣言した定数バッファ・変数・型がそのまま答えになり、作ったオブジェクトは最後の参照と共に消える。

use proptest::prelude::{ProptestConfig, prop_assert, prop_assert_eq, proptest};
use sake_shader::preprocess::{Naming, Outcome, State as Source, Verdict, sealed};
use sake_winapi::args::{ComObject, Index};
use sake_winapi::portable::{ByteSize, WordOut};
use sake_winapi::word::Word;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Operation, Step};

use super::objects::{Get, Owned};
use super::{IID_ELEVEN, Made, Reflect, Reflections, Release, S_OK, State, buffers, queries, types};
use crate::compiler::container::E_FAIL;

/// 入れ物を置く番地。
const DATA: u32 = 0x1_0000;
/// IID を置く番地。
const IID: u32 = 0x100;
/// 出力先の番地。
const OUT: u32 = 0x200;
/// 反映の番地。
const THIS: u32 = 0x10;
/// 写しの番地。
const BLOCK: u32 = 0x5000;
/// 定数バッファごとに `counts` 個の float4 を持ち、全てを使うピクセルシェーダー。
fn source(counts: &[u32]) -> String {
    let mut text = String::new();
    let mut sum = String::from("a");
    for (buffer, count) in counts.iter().enumerate() {
        text.push_str(&format!("cbuffer B{buffer}:register(b{buffer}){{"));
        for variable in 0..*count {
            text.push_str(&format!("float4 v{buffer}_{variable};"));
            sum.push_str(&format!("+v{buffer}_{variable}"));
        }
        text.push('}');
    }
    text.push_str(&format!("float4 main(float4 a:A):SV_Target{{return {sum};}}"));
    text
}

/// 翻訳した入れ物。
fn compiled(counts: &[u32]) -> Vec<u8> {
    let state = Source::new(sealed(source(counts).as_bytes()), b"memory", Vec::new(), false);
    let order = sake_hlsl::Order { target: b"ps_5_0", entry: sake_hlsl::Entry::Named(b"main"), flags: 0, effect: 0, torn: None, naming: Naming::Whole, defines: &[], reader: sake_hlsl::Reader::Guest };
    match sake_hlsl::compile(state, order) {
        Ok(Outcome { verdict: Verdict::Made { result: 0, code: Some(code) }, .. }) => code,
        other => panic!("翻訳できない: {other:?}"),
    }
}

/// 入れ物と IID と 0 の出力先を持つメモリ。
fn memory(bytes: &[u8]) -> sake_ordered::BTreeMap<u32, u8> {
    let mut held: sake_ordered::BTreeMap<u32, u8> = (DATA..).zip(bytes.iter().copied()).collect();
    held.extend((IID..).zip(IID_ELEVEN));
    held.extend((OUT..OUT.wrapping_add(256)).map(|at| (at, 0)));
    held
}

/// `guest` の `at` の語。
fn word(guest: &mut Guest<'_>, at: u32) -> u32 {
    u32::from_le_bytes(guest.read(Va::new(at)).unwrap())
}

/// 反映を一つ作る。
fn reflected(reflections: &mut Reflections, held: &mut sake_ordered::BTreeMap<u32, u8>, size: u32) -> Owned {
    let args = (Va::new(DATA), ByteSize(size), Va::new(IID), WordOut::narrow(Va::new(OUT)));
    let Ok(Step::Ask(ask, next)) = Reflect::start(State { reflections, guest: Guest::sole(held), word: Word::Narrow }, args) else { panic!("反映を頼まない") };
    let mut from = 0x20;
    let mut some = |count: usize| {
        let made: Vec<u32> = (from..).take(count).collect();
        from = from.wrapping_add(0x40);
        made
    };
    let owned = Owned { buffers: some(ask.buffers), variables: some(ask.variables), types: some(ask.types) };
    let made = Made { this: THIS, block: BLOCK, owned: owned.clone() };
    assert!(matches!(Reflect::resume(State { reflections, guest: Guest::sole(held), word: Word::Narrow }, next, made), Ok(Step::Done(Answer { value: S_OK, .. }))));
    owned
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    #[test]
    fn declared_buffers_and_variables_are_answered(counts in proptest::collection::vec(1u32..5, 1..4)) {
        let bytes = compiled(&counts);
        let mut held = memory(&bytes);
        let mut reflections = Reflections::default();
        let owned = reflected(&mut reflections, &mut held, u32::try_from(bytes.len()).unwrap());
        prop_assert_eq!(owned.buffers.len(), counts.len());
        macro_rules! state {
            () => {
                State { reflections: &mut reflections, guest: Guest::sole(&mut held), word: Word::Narrow }
            };
        }
        let this = ComObject(THIS);
        prop_assert_eq!(queries::get_desc(state!(), (this, Va::new(OUT))).unwrap().value, S_OK);
        prop_assert_eq!(word(&mut Guest::sole(&mut held), OUT.wrapping_add(12)), u32::try_from(counts.len()).unwrap());
        prop_assert_eq!(queries::get_min_feature_level(state!(), (this, Va::new(OUT))).unwrap().value, S_OK);
        let none = Va::new(0);
        prop_assert_eq!(queries::get_thread_group_size(state!(), (this, none, none, none)).unwrap().value, 0);
        prop_assert_eq!(queries::get_resource_binding_desc(state!(), (this, Index(0), Va::new(OUT))).unwrap().value, S_OK);
        prop_assert_eq!(word(&mut Guest::sole(&mut held), OUT.wrapping_add(8)), 0);
        prop_assert_eq!(queries::get_resource_binding_desc_by_name(state!(), (this, none, Va::new(OUT))).unwrap().value, super::E_INVALIDARG);
        for (&buffer, &count) in owned.buffers.iter().zip(&counts) {
            prop_assert_eq!(buffers::get_desc(state!(), (ComObject(buffer), Va::new(OUT))).unwrap().value, S_OK);
            prop_assert_eq!(word(&mut Guest::sole(&mut held), OUT.wrapping_add(8)), count);
            prop_assert_eq!(word(&mut Guest::sole(&mut held), OUT.wrapping_add(12)), count.wrapping_mul(16));
        }
        for (&variable, start) in owned.variables.iter().zip(counts.iter().flat_map(|&count| (0..count).map(|index| index.wrapping_mul(16)))) {
            prop_assert_eq!(buffers::variable_get_desc(state!(), (ComObject(variable), Va::new(OUT))).unwrap().value, S_OK);
            prop_assert_eq!(word(&mut Guest::sole(&mut held), OUT.wrapping_add(4)), start);
            prop_assert_eq!(word(&mut Guest::sole(&mut held), OUT.wrapping_add(8)), 16);
            prop_assert_eq!(buffers::variable_get_interface_slot(&mut reflections, (ComObject(variable), Index(0))).unwrap().value, u32::MAX);
        }
        for &kind in &owned.types {
            let kind = ComObject(kind);
            prop_assert_eq!(types::get_desc(state!(), (kind, Va::new(OUT))).unwrap().value, S_OK);
            prop_assert_eq!(word(&mut Guest::sole(&mut held), OUT.wrapping_add(12)), 4);
            prop_assert_eq!(types::is_equal(state!(), (kind, Va::new(OUT))).map(|answer| answer.value).ok(), None);
            prop_assert_eq!(types::get_sub_type(&mut reflections, (kind,)).unwrap().value, 0);
            prop_assert_eq!(types::get_base_class(&mut reflections, (kind,)).unwrap().value, 0);
            prop_assert_eq!(types::get_num_interfaces(&mut reflections, (kind,)).unwrap().value, 0);
        }
        // 無いものの番号は、無いもののオブジェクトを一度だけ作って返す
        let past = (this, Index(9));
        let Ok(Step::Ask(super::MakeNothing, next)) = Get::<queries::ConstantBufferByIndex>::start(state!(), past) else { return Err(proptest::test_runner::TestCaseError::fail("組を頼まない")) };
        let nothing = super::objects::Nothing { buffer: 0x900, variable: 0x901, kind: 0x902, label: 0x903 };
        let made = Get::<queries::ConstantBufferByIndex>::resume(state!(), next, nothing);
        let right = matches!(made, Ok(Step::Done(Answer { value: 0x900, .. })));
        prop_assert!(right);
        let again = Get::<queries::ConstantBufferByIndex>::start(state!(), past);
        let right = matches!(again, Ok(Step::Done(Answer { value: 0x900, .. })));
        prop_assert!(right);
        prop_assert_eq!(buffers::get_desc(state!(), (ComObject(0x900), Va::new(OUT))).unwrap().value, E_FAIL);
        let Ok(Step::Ask(gone, 0)) = Release::start(&mut reflections, (this,)) else { return Err(proptest::test_runner::TestCaseError::fail("空けるのを頼まない")) };
        prop_assert_eq!(gone.owned, owned.clone());
        for address in owned.all() {
            prop_assert!(buffers::get_desc(state!(), (ComObject(address), Va::new(OUT))).is_err());
        }
    }
}
