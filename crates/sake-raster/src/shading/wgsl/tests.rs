//! 生成した WGSL が、どの命令の並びでも検査に通ることの試験。

use proptest::prelude::*;

use super::super::program::{Binary, Exit, Lod, Moved, PARTS, Place, Read, Recipe, Sample, Stage, Step, Unary, Value, Write};
use super::translate;

mod differential;

use differential::{Deep, deep};

/// 呼ぶ側が足す部分。
const CALLER: &str = "
fn sample(view: u32, sampler: u32, at: Reg, given: bool, level: vec4<u32>) -> Reg { return at; }
@compute @workgroup_size(1) fn main() { shade(); }
";

const UNARY: [Unary; 28] = [
    Unary::Move, Unary::Exp, Unary::Fraction, Unary::ToInt, Unary::ToUint, Unary::FromInt, Unary::FromUint, Unary::Log,
    Unary::Nearest, Unary::Floor, Unary::Ceil, Unary::Trunc, Unary::InverseRoot, Unary::Root, Unary::Not, Unary::Negate, Unary::SlopeAcross, Unary::SlopeDown,
    Unary::SlopeAcrossFine, Unary::SlopeDownFine,
    Unary::Reciprocal, Unary::ToHalf, Unary::FromHalf, Unary::CountBits, Unary::FirstHigh, Unary::FirstLow, Unary::FirstHighSigned, Unary::ReverseBits,
];

const BINARY: [Binary; 27] = [
    Binary::Add, Binary::Mul, Binary::Div, Binary::Min, Binary::Max, Binary::Equal, Binary::Unequal, Binary::Less, Binary::AtLeast,
    Binary::And, Binary::Or, Binary::Xor, Binary::AddInt, Binary::SubtractInt, Binary::EqualInt, Binary::UnequalInt, Binary::LessInt,
    Binary::AtLeastInt, Binary::MinInt, Binary::MaxInt, Binary::LessUint, Binary::AtLeastUint, Binary::Left, Binary::Right, Binary::RightUint,
    Binary::MinUint, Binary::MaxUint,
];

/// 検査の失敗の理由。通れば `None`。
fn rejected(text: &str) -> Option<String> {
    let module = match naga::front::wgsl::parse_str(text) {
        Ok(module) => module,
        Err(error) => return Some(error.emit_to_string(text)),
    };
    naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty())
        .validate(&module)
        .err()
        .map(|error| format!("{error:?}"))
}

fn places() -> impl Strategy<Value = Place> {
    prop_oneof![
        (0usize..5).prop_map(Place::Temp),
        (0usize..5).prop_map(Place::Input),
        (0usize..5).prop_map(Place::Output),
        (0usize..3, 0usize..5).prop_map(|(slot, at)| Place::Constant(slot, at)),
        (0usize..3, 0usize..5).prop_map(|(array, at)| Place::Array(array, at)),
        prop_oneof![0usize..5, Just(usize::MAX)].prop_map(Place::Table),
        Just(Place::Depth),
    ]
}

fn moves() -> impl Strategy<Value = Option<Moved>> {
    proptest::option::of((0usize..5, 0usize..PARTS).prop_map(|(temp, part)| Moved { temp, part }))
}

fn parts() -> impl Strategy<Value = [usize; PARTS]> {
    proptest::array::uniform4(0usize..PARTS)
}

fn reads() -> impl Strategy<Value = Read> {
    let value = prop_oneof![
        proptest::array::uniform4(any::<u32>()).prop_map(Value::Literal),
        (places(), moves(), parts()).prop_map(|(place, moved, parts)| Value::Register { place, moved, parts }),
    ];
    (value, any::<bool>(), any::<bool>()).prop_map(|(value, absolute, negative)| Read { value, absolute, negative })
}

fn writes() -> impl Strategy<Value = Write> {
    (proptest::option::of(places()), moves(), proptest::array::uniform4(any::<bool>()), any::<bool>())
        .prop_map(|(place, moved, mask, saturate)| Write { place, moved, mask, saturate })
}

/// 分岐を持たない命令。
/// 組み立ての途中の型はスタックを食うので、箱に入れて返す。
fn plain() -> BoxedStrategy<Step> {
    prop_oneof![
        (0..UNARY.len(), writes(), reads()).prop_map(|(op, to, a)| Step::One(UNARY[op], to, a)),
        (0..BINARY.len(), writes(), reads(), reads()).prop_map(|(op, to, a, b)| Step::Two(BINARY[op], to, a, b)),
        (writes(), reads(), reads(), reads()).prop_map(|(to, a, b, c)| Step::Mad(to, a, b, c)),
        (writes(), reads(), reads(), reads()).prop_map(|(to, a, b, c)| Step::Choose(to, a, b, c)),
        (writes(), reads(), reads(), reads()).prop_map(|(to, a, b, c)| Step::IntMad(to, a, b, c)),
        (any::<bool>(), writes(), writes(), reads(), reads()).prop_map(|(signed, high, low, a, b)| Step::Product(signed, high, low, a, b)),
        (writes(), writes(), reads(), reads()).prop_map(|(quotient, rest, a, b)| Step::Quotient(quotient, rest, a, b)),
        (writes(), writes(), reads()).prop_map(|(sine, cosine, from)| Step::SinCos(sine, cosine, from)),
        (2usize..=PARTS, writes(), reads(), reads()).prop_map(|(width, to, a, b)| Step::Dot(width, to, a, b)),
        (writes(), reads(), 0usize..3, parts(), 0usize..3, proptest::option::of(reads())).prop_map(|(to, at, view, parts, sampler, level)| {
            Step::Sample(Sample { form: crate::shading::program::Form::Plane, to, at, view, parts, sampler, lod: level.map_or(Lod::Slopes, Lod::Given), reference: None, moved: [0; 3] })
        }),
        (any::<bool>(), reads()).prop_map(|(wanted, test)| Step::Discard(wanted, test)),
    ]
    .boxed()
}

/// 出る先。
fn exits() -> impl Strategy<Value = Exit> {
    prop_oneof![Just(Exit::Loop), Just(Exit::Round), Just(Exit::Shader)]
}

/// 条件と繰り返しが対になった命令の並び。
fn blocks() -> impl Strategy<Value = Vec<Step>> {
    plain().prop_map(|step| vec![step]).prop_recursive(4, 24, 3, |inner| {
        let body = proptest::collection::vec(inner, 0..3).prop_map(|parts| parts.concat());
        prop_oneof![
            (any::<bool>(), reads(), body.clone(), proptest::option::of(body.clone())).prop_map(|(wanted, test, first, other)| {
                let mut made = vec![Step::If(wanted, test, 0)];
                made.extend(first);
                if let Some(other) = other {
                    made.push(Step::Else(0));
                    made.extend(other);
                }
                made.push(Step::EndIf);
                made
            }),
            (any::<bool>(), reads(), any::<bool>(), exits(), proptest::option::of((any::<bool>(), reads())), body).prop_map(|(wanted, test, inside, exit, left, body)| {
                let mut made = vec![Step::Loop];
                made.extend(body);
                if inside {
                    made.extend([Step::If(wanted, test, 0), Step::Leave(exit, left), Step::EndIf]);
                } else {
                    made.push(Step::Leave(exit, left));
                }
                made.push(Step::EndLoop(0));
                made
            }),
        ]
    })
}

fn recipes(_: &Deep) -> impl Strategy<Value = Recipe> {
    let sizes = (0usize..4, 0usize..4, 0usize..4, proptest::collection::vec(1usize..4, 0..3));
    let table = proptest::collection::vec(proptest::array::uniform4(any::<u32>()), 0..3);
    let buffers = proptest::collection::vec((0u32..3, 1u32..4), 0..3);
    (any::<bool>(), proptest::collection::vec(blocks(), 0..6), sizes, table, buffers).prop_map(|(vertex, steps, (temps, inputs, outputs, arrays), table, buffers)| {
        let mut steps = steps.concat();
        steps.push(Step::Return);
        Recipe {
            stage: if vertex { Stage::Vertex } else { Stage::Pixel },
            steps,
            temps,
            arrays,
            inputs,
            outputs,
            declared: 1u32.checked_shl(u32::try_from(outputs).unwrap_or(0)).map_or(u32::MAX, |bit| bit.wrapping_sub(1)),
            reads: Vec::new(),
            holds: Vec::new(),
            systems: Vec::new(),
            position: None,
            table,
            buffers,
            pickers: Vec::new(),
            views: Vec::new(), forms: Vec::new(),
            depth: false,
            discards: false,
            group: [0; 3],
            stores: Vec::new(), bindings: Vec::new(), shared: Vec::new(),
        }
    })
}

#[test]
fn every_step_becomes_valid_wgsl() {
    deep(|stack| {
        proptest!(ProptestConfig::with_cases(500), |(code in recipes(&stack))| {
            let text = translate(&code) + CALLER;
            prop_assert_eq!(rejected(&text), None, "{}", text);
        });
    });
}

#[test]
fn a_broken_module_is_rejected() {
    assert!(rejected(&format!("{CALLER}fn shade() {{ let a = 1u + 1.0; }}")).is_some());
}

#[test]
fn literals_are_not_constant_expressions() {
    // 定数の式の折り返しや 32 以上のずれは、ブラウザの検査が拒む (naga は通すことがある)。
    let literal = |word| Read { value: Value::Literal([word; PARTS]), absolute: false, negative: false };
    let to = Write { place: Some(Place::Temp(0)), moved: None, mask: [true; PARTS], saturate: false };
    let code = Recipe { stage: Stage::Pixel, steps: vec![Step::Two(Binary::Left, to, literal(7), literal(40)), Step::Return], temps: 1, arrays: Vec::new(), inputs: 0, outputs: 0, declared: 0, reads: Vec::new(), holds: Vec::new(), systems: Vec::new(), position: None, table: Vec::new(), buffers: Vec::new(), pickers: Vec::new(), views: Vec::new(), forms: Vec::new(), depth: false, discards: false, group: [0; 3], stores: Vec::new(), bindings: Vec::new(), shared: Vec::new() };
    let text = translate(&code);
    assert!(text.contains("given_word(40u)") && !text.contains("vec4<u32>(40u)"), "{text}");
}
