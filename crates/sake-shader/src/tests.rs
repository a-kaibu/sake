//! どんなバイト列を読ませても、答えるか拒むかで終わること。

use proptest::prelude::*;

use crate::body::Body;
use crate::preprocess::{Input, run, sealed};
use crate::program::read_program;
use crate::resources::read_resources;
use crate::signature::read_signature;

/// 小さい数と任意の語が混ざる区画。位置や数の欄が区画の中を指すことが多くなる。
fn section() -> impl Strategy<Value = Vec<u8>> {
    let word = prop_oneof![0u32..64, any::<u32>()];
    prop::collection::vec(word, 0..96).prop_map(|words| words.into_iter().flat_map(u32::to_le_bytes).collect())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn any_section_is_read_or_refused(bytes in section(), start in 0u32..256, pixel in any::<bool>(), tag in prop::sample::select(vec![*b"ISGN", *b"ISG1", *b"OSGN", *b"OSG5", *b"OSG1", *b"PCSG", *b"PSG1"])) {
        let body = Body::new(&bytes, start);
        let _program = read_program(&body);
        let _resources = read_resources(&body);
        let _signature = read_signature(&body, tag, pixel);
    }
}

/// 指示と展開の材料。
const WORDS: [&str; 34] = [
    "#define", "#undef", "#if", "#ifdef", "#ifndef", "#elif", "#else", "#endif", "#include", "#pragma", "#line", "#error", "defined", "A", "B", "F", "(", ")", ",", "##", "#", "...", "__LINE__", "__FILE__", "1", "0", "+", "/", "\"a\"", "<a>", "\\", "/*", "*/", "\n",
];

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2048))]

    #[test]
    fn any_directives_are_answered_or_refused(words in prop::collection::vec(prop::sample::select(WORDS.to_vec()), 0..40), handler in any::<bool>()) {
        let source = sealed(words.join(" ").as_bytes());
        let input = Input { source, name: b"memory".to_vec(), defines: Vec::new(), handler };
        let first = run(&input, &[]);
        prop_assert_eq!(first, run(&input, &[]));
    }
}
