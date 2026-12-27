//! 翻訳の性質の試験: どんな並びの字句でも落ちないこと、符号なし整数の定数の畳み込みが Rust の計算と同じこと、
//! 作った入れ物を読む側が受け付けること。

use proptest::prelude::*;
use sake_shader::container::{Chunk, Container};
use sake_shader::disassemble::{Look, text};
use sake_shader::dxbc::intact;
use sake_shader::preprocess::{Naming, Outcome, State, Verdict, sealed};

use super::{Entry, Halted, Order, Reader, Refusal, compile, is_library};

/// `source` を `target` で翻訳する。
fn translate(source: &str, target: &str, flags: u32) -> Result<Outcome, Halted> {
    let state = State::new(sealed(source.as_bytes()), b"memory", Vec::new(), false);
    let order = Order { target: target.as_bytes(), entry: Entry::Named(b"main"), flags, effect: 0, torn: None, naming: Naming::Whole, defines: &[], reader: Reader::Guest };
    compile(state, order)
}

/// 全ての要素が書かれた数の並びを変わる番号で書き換える組は、実行するだけの読み手にだけ翻訳する。
#[test]
fn written_tables_are_translated_for_the_machine_only() {
    let source = "int n; float4 main(float4 a:A):SV_Target{ float x[2]={1,2}; x[n]=a.x; return x[0]+x[1]; }";
    let state = || State::new(sealed(source.as_bytes()), b"memory", Vec::new(), false);
    let order = |reader| Order { target: b"ps_4_0", entry: Entry::Named(b"main"), flags: 0, effect: 0, torn: None, naming: Naming::Whole, defines: &[], reader };
    assert!(matches!(compile(state(), order(Reader::Guest)), Err(Halted::Refused(Refusal::ConstantWrite))));
    assert!(matches!(compile(state(), order(Reader::Machine)), Ok(Outcome { verdict: Verdict::Made { code: Some(_), .. }, .. })));
}

/// 翻訳できた時のバイト列。
fn code(source: &str) -> Vec<u8> {
    match translate(source, "ps_5_0", 0) {
        Ok(Outcome { verdict: Verdict::Made { result: 0, code: Some(code) }, .. }) => code,
        other => panic!("翻訳できない: {source}: {other:?}"),
    }
}

/// 入れ物の `at` からの語。
fn word(bytes: &[u8], at: u32) -> u32 {
    let start = usize::try_from(at).expect("小さい入れ物");
    let four = bytes.get(start..).and_then(<[u8]>::first_chunk::<4>).expect("入れ物の中の語");
    u32::from_le_bytes(*four)
}

/// 頭の表のとおりに区画を並べた入れ物。
fn opened(bytes: Vec<u8>) -> Container {
    let chunks = (0..word(&bytes, 28))
        .map(|entry| {
            let at = word(&bytes, entry.saturating_mul(4).saturating_add(32));
            Chunk { tag: word(&bytes, at).to_le_bytes(), body: at.saturating_add(8), size: word(&bytes, at.saturating_add(4)) }
        })
        .collect();
    Container { data: sake_mem::guest::Va::new(0x1_0000), total: word(&bytes, 24), chunks, bytes }
}

/// 定数バッファと入力を読む浮動小数の式。
fn floats() -> impl Strategy<Value = String> {
    let leaf = prop_oneof![
        prop::sample::select(vec!["a", "b", "p", "a.wzyx", "p.xxyy"]).prop_map(String::from),
        (0u16..100).prop_map(|value| format!("float4({value}, 0.5, -1, 2)")),
    ];
    leaf.prop_recursive(3, 16, 2, |inner| {
        let operators = prop::sample::select(vec!["+", "-", "*"]);
        let calls = prop::sample::select(vec!["min", "max"]);
        prop_oneof![
            (inner.clone(), operators, inner.clone()).prop_map(|(left, operator, right)| format!("({left} {operator} {right})")),
            (calls, inner.clone(), inner.clone()).prop_map(|(call, left, right)| format!("{call}({left}, {right})")),
            (prop::sample::select(vec!["abs", "saturate", "frac"]), inner).prop_map(|(call, value)| format!("{call}({value})")),
        ]
    })
}

/// 字句の並びの材料。
const WORDS: [&str; 40] = [
    "float", "float4", "int", "uint", "bool", "return", "if", "else", "for", "while", "struct", "cbuffer", "register", "(", ")", "{", "}", "[", "]", ";", ",", ".", ":", "=", "+", "-", "*", "/", "<", ">", "a", "b", "main", "SV_Target", "POSITION", "1", "0.5", "x", "static", "const",
];

/// 符号なし整数の式。
#[derive(Clone, Debug)]
enum Sum {
    /// 定数。
    Value(u32),
    /// 二つの式を一つの演算でつなぐ。
    Join(Box<Sum>, &'static str, Box<Sum>),
}

impl Sum {
    /// HLSL の文。
    fn text(&self) -> String {
        match self {
            Self::Value(value) => format!("{value}u"),
            Self::Join(left, operator, right) => format!("({} {operator} {})", left.text(), right.text()),
        }
    }

    /// Rust で計算した値 (桁あふれは回り、ずらす数は下の 5 ビット)。
    fn value(&self) -> u32 {
        match self {
            Self::Value(value) => *value,
            Self::Join(left, operator, right) => {
                let (left, right) = (left.value(), right.value());
                match *operator {
                    "+" => left.wrapping_add(right),
                    "-" => left.wrapping_sub(right),
                    "*" => left.wrapping_mul(right),
                    "&" => left & right,
                    "|" => left | right,
                    "^" => left ^ right,
                    "<<" => left.wrapping_shl(right),
                    ">>" => left.wrapping_shr(right),
                    other => panic!("知らない演算 {other}"),
                }
            }
        }
    }
}

/// 深さの限られた式。
fn sums() -> impl Strategy<Value = Sum> {
    any::<u32>().prop_map(Sum::Value).prop_recursive(3, 12, 2, |inner| {
        let operators = prop::sample::select(vec!["+", "-", "*", "&", "|", "^", "<<", ">>"]);
        (inner.clone(), operators, inner).prop_map(|(left, operator, right)| Sum::Join(Box::new(left), operator, Box::new(right)))
    })
}

/// 値を一つ返すピクセルシェーダ。
fn returning(expression: &str) -> String {
    format!("uint4 main() : SV_Target {{ return ({expression}).xxxx; }}")
}

#[test]
fn different_constants_make_different_code() {
    assert_ne!(code(&returning("1u")), code(&returning("2u")));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn any_tokens_compile_or_answer(words in prop::collection::vec(prop::sample::select(WORDS.to_vec()), 0..60), vertex in any::<bool>(), flags in prop::sample::select(vec![0, 4, 8, 16, 0x800, 0x1000])) {
        let source = words.join(" ");
        let _answer = translate(&source, if vertex { "vs_4_0" } else { "ps_5_0" }, flags);
    }

    #[test]
    fn unsigned_constants_fold_as_rust_computes(sum in sums()) {
        prop_assert_eq!(code(&returning(&sum.text())), code(&returning(&format!("{}u", sum.value()))));
    }

    #[test]
    fn made_code_is_readable(expression in floats()) {
        let source = format!("float4 a; float4 b; float4 main(float4 p : POSITION) : SV_Target {{ return {expression}; }}");
        let bytes = code(&source);
        prop_assert!(intact(&bytes));
        let container = opened(bytes);
        prop_assert_eq!(u32::try_from(container.bytes.len()), Ok(container.total));
        let listing = text(&container, Look::of(0).expect("旗の無い書き方"), b"");
        prop_assert!(listing.is_ok_and(|listing| listing.windows(6).any(|line| line == b"ps_5_0")), "{}", source);
    }
}

proptest! {
    /// ライブラリの対象は `lib_` の五つだけで、一文字でも違えばどれでもない。
    #[test]
    fn only_whole_library_names_are_libraries(stage in prop::sample::select(vec!["lib", "vs", "ps", "cs", "fx", "LIB"]), version in prop::sample::select(vec!["4_0", "4_1", "5_0", "4_0_level_9_1", "4_0_level_9_3", "5_1", "6_0", ""]), at: prop::sample::Index, byte: u8) {
        let mut name = format!("{stage}_{version}").into_bytes();
        let known = stage == "lib" && !["5_1", "6_0", ""].contains(&version);
        prop_assert_eq!(is_library(&name), known);
        let at = at.index(name.len());
        let changed = name.get_mut(at).is_some_and(|slot| std::mem::replace(slot, byte) != byte);
        let digit = byte == b'0' || byte == b'1' || byte == b'3';
        prop_assert!(!known || !changed || digit || !is_library(&name));
    }
}
