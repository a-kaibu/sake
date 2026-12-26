//! 前処理の性質: マクロの展開と条件の選び方は、文字を並べ替えるだけの小さな模型と同じ答えになる。

#[cfg(test)]
mod preprocess {
    use proptest::prelude::*;
    use sake_shader::preprocess::{Input, Outcome, Refusal, State, Stop, Verdict, Warnings, defined, parse, run, sealed, stopped, whole};
    use std::fmt::Write as _;

    /// マクロの数。
    const MACROS: usize = 6;
    /// 引数を取るマクロの、引数の数。
    const PARAMETERS: usize = 2;

    /// マクロの本体の字句。
    #[derive(Clone, Debug)]
    enum Piece {
        /// 展開しない語。
        Plain(String),
        /// 後ろのマクロ。番号は、そのマクロから数えた差。
        Later(usize),
        /// 引数。
        Parameter(usize),
        /// 引数を取るマクロの呼び出し。
        Call(usize, [Vec<Piece>; PARAMETERS]),
    }

    fn plain() -> impl Strategy<Value = Piece> {
        prop::sample::select(vec!["x", "y", "+", "1", "0.5", ";", "*=", "<<=", "\"s\""]).prop_map(|word| Piece::Plain(word.to_owned()))
    }

    /// 引数の中の字句。
    fn given() -> impl Strategy<Value = Piece> {
        prop_oneof![plain(), (0..MACROS).prop_map(Piece::Later)]
    }

    /// 本体の字句。
    fn piece() -> impl Strategy<Value = Piece> {
        prop_oneof![
            3 => plain(),
            2 => (0..MACROS).prop_map(Piece::Later),
            2 => (0..PARAMETERS).prop_map(Piece::Parameter),
            1 => (0..MACROS, prop::array::uniform2(prop::collection::vec(given(), 1..4))).prop_map(|(at, given)| Piece::Call(at, given)),
        ]
    }

    /// マクロ `at` (引数を取るなら F、取らないなら M) の、`skip` だけ後ろの番号。無ければ `None`。
    fn later(at: usize, skip: usize) -> Option<usize> {
        at.checked_add(skip).filter(|at| *at < MACROS)
    }

    /// 字句の並びを書いた文字。`from` より前のマクロは書かない (循環しない)。
    fn written(pieces: &[Piece], from: usize) -> String {
        let mut text = String::new();
        for piece in pieces {
            let word = match piece {
                Piece::Plain(word) => word.clone(),
                Piece::Later(skip) => later(from, *skip).map_or("z".to_owned(), |at| format!("M{at}")),
                Piece::Parameter(at) => format!("p{at}"),
                Piece::Call(skip, [first, second]) => later(from, *skip).map_or("z".to_owned(), |at| format!("F{at} ( {}, {})", written(first, from), written(second, from))),
            };
            text.push_str(&word);
            text.push(' ');
        }
        text
    }

    /// 模型の展開。`arguments` は展開し終えた引数。
    fn expanded(pieces: &[Piece], from: usize, (objects, functions): (&[Vec<Piece>], &[Vec<Piece>]), arguments: &[Vec<String>]) -> Vec<String> {
        let bodies = (objects, functions);
        pieces.iter().flat_map(|piece| match piece {
            Piece::Plain(word) => vec![word.clone()],
            Piece::Later(skip) => later(from, *skip).map_or(vec!["z".to_owned()], |at| expanded(&objects[at], at.saturating_add(1), bodies, &[])),
            Piece::Parameter(at) => arguments.get(*at).cloned().unwrap_or_else(|| vec![format!("p{at}")]),
            Piece::Call(skip, given) => later(from, *skip).map_or(vec!["z".to_owned()], |at| {
                let given = given.each_ref().map(|given| expanded(given, from, bodies, arguments));
                expanded(&functions[at], at.saturating_add(1), bodies, &given)
            }),
        }).collect()
    }

    fn answered(source: &str, defines: Vec<(Vec<u8>, Vec<u8>)>) -> Result<Outcome, Refusal> {
        run(&Input { source: sealed(source.as_bytes()), name: b"memory".to_vec(), defines, handler: false }, &[])
    }

    /// 答えの、`#line` の行を除いた語。
    fn words(outcome: &Outcome) -> Option<Vec<String>> {
        let Verdict::Done(text) = &outcome.verdict else { return None };
        let text = String::from_utf8_lossy(text.strip_suffix(&[0])?);
        Some(text.lines().filter(|line| !line.starts_with("#line")).flat_map(str::split_whitespace).map(str::to_owned).collect())
    }

    /// 条件の木。
    #[derive(Clone, Debug)]
    enum Block {
        Word(u8),
        Choice(Vec<(Test, Vec<Block>)>, Option<Vec<Block>>),
    }

    /// 条件。
    #[derive(Clone, Copy, Debug)]
    enum Test {
        Number(u8),
        Defined(bool, usize),
        Equal(usize, u8),
        Both(bool, bool),
    }

    fn test() -> impl Strategy<Value = Test> {
        prop_oneof![
            (0..3u8).prop_map(Test::Number),
            (any::<bool>(), 0..4usize).prop_map(|(wanted, at)| Test::Defined(wanted, at)),
            (0..2usize, 0..3u8).prop_map(|(at, value)| Test::Equal(at, value)),
            any::<(bool, bool)>().prop_map(|(one, two)| Test::Both(one, two)),
        ]
    }

    fn blocks() -> impl Strategy<Value = Vec<Block>> {
        let leaf = prop::collection::vec(any::<u8>().prop_map(Block::Word), 0..3);
        leaf.prop_recursive(4, 40, 3, |inner| {
            let choice = (prop::collection::vec((test(), inner.clone()), 1..4), prop::option::of(inner.clone())).prop_map(|(arms, rest)| Block::Choice(arms, rest));
            prop::collection::vec(prop_oneof![any::<u8>().prop_map(Block::Word), choice], 0..4)
        })
    }

    impl Test {
        /// 条件の文字。二つのマクロ D0 と D1 だけが定義してある。
        fn text(self) -> String {
            match self {
                Test::Number(value) => value.to_string(),
                Test::Defined(true, at) => format!("defined(D{at})"),
                Test::Defined(false, at) => format!("!defined D{at}"),
                Test::Equal(at, value) => format!("D{at} == {value}"),
                Test::Both(one, two) => format!("{} && ({} || 0)", u8::from(one), u8::from(two)),
            }
        }

        fn holds(self, values: [u8; 2]) -> bool {
            match self {
                Test::Number(value) => value != 0,
                Test::Defined(wanted, at) => (at < values.len()) == wanted,
                Test::Equal(at, value) => values.get(at) == Some(&value),
                Test::Both(one, two) => one && two,
            }
        }
    }

    /// 木を書いた文字。
    fn listed(blocks: &[Block], out: &mut String) -> std::fmt::Result {
        for block in blocks {
            match block {
                Block::Word(word) => writeln!(out, "w{word}")?,
                Block::Choice(arms, rest) => {
                    for (index, (test, body)) in arms.iter().enumerate() {
                        writeln!(out, "{} {}", if index == 0 { "#if" } else { "#elif" }, test.text())?;
                        listed(body, out)?;
                    }
                    if let Some(rest) = rest {
                        writeln!(out, "#else")?;
                        listed(rest, out)?;
                    }
                    writeln!(out, "#endif")?;
                }
            }
        }
        Ok(())
    }

    /// 模型の選んだ語。
    fn chosen(blocks: &[Block], values: [u8; 2]) -> Vec<String> {
        blocks.iter().flat_map(|block| match block {
            Block::Word(word) => vec![format!("w{word}")],
            Block::Choice(arms, rest) => {
                let taken = arms.iter().find(|(test, _)| test.holds(values)).map(|(_, body)| body).or(rest.as_ref());
                taken.map_or(Vec::new(), |body| chosen(body, values))
            }
        }).collect()
    }

    proptest! {
        /// 循環しないマクロの展開は、本体を順に置き換えるだけの模型と同じ。定義の順には依らない。
        /// 空の引数は Windows が拒むので、本体はどれも空にしない。
        #[test]
        fn macros_expand_like_the_model(
            objects in prop::collection::vec(prop::collection::vec(piece(), 1..4), MACROS),
            functions in prop::collection::vec(prop::collection::vec(piece(), 1..5), MACROS),
            text in prop::collection::vec(piece(), 0..8),
            backward: bool,
        ) {
            let mut lines: Vec<String> = objects.iter().zip(0usize..).map(|(body, at)| format!("#define M{at} {}\n", written(body, at.saturating_add(1)))).collect();
            lines.extend(functions.iter().zip(0usize..).map(|(body, at)| format!("#define F{at}(p0, p1) {}\n", written(body, at.saturating_add(1)))));
            if backward {
                lines.reverse();
            }
            let source = format!("{}{}\n", lines.concat(), written(&text, 0));
            let made = answered(&source, Vec::new());
            let expected = expanded(&text, 0, (&objects, &functions), &[]);
            prop_assert_eq!(made.map(|made| (words(&made), String::from_utf8_lossy(&made.errors).into_owned())), Ok((Some(expected), String::new())), "{}", source);
        }

        /// 渡された定義は、先頭に書いた `#define` と同じ展開になる。
        #[test]
        fn given_defines_act_like_directives(objects in prop::collection::vec(prop::collection::vec(given(), 1..4), MACROS), text in prop::collection::vec(given(), 0..8)) {
            let given: Vec<(Vec<u8>, Vec<u8>)> = objects.iter().zip(0usize..).map(|(body, at)| (format!("M{at}").into_bytes(), written(body, at.saturating_add(1)).into_bytes())).collect();
            let mut state = State::new(sealed(b""), b"memory", Vec::new(), false);
            prop_assert!(matches!(defined(&mut state, &given), Ok(true)));
            let made = answered(&written(&text, 0), given);
            prop_assert_eq!(made.ok().as_ref().and_then(words), Some(expanded(&text, 0, (&objects, &[]), &[])));
        }

        /// 条件の入れ子は、初めに成り立つ枝だけを残す。
        #[test]
        fn conditions_keep_the_first_true_branch(blocks in blocks(), values in [0..3u8, 0..3u8]) {
            let [first, second] = values;
            let mut source = format!("#define D0 {first}\n#define D1 {second}\n");
            prop_assert!(listed(&blocks, &mut source).is_ok());
            let made = answered(&source, Vec::new());
            prop_assert_eq!(made.map(|made| (words(&made), made.errors)), Ok((Some(chosen(&blocks, values)), Vec::new())), "{}", source);
        }

        /// 小数の字句は、書いた値と小文字の接尾辞に戻る。
        #[test]
        fn written_reals_are_read_back(value in any::<f64>().prop_filter("有限", |value| value.is_finite()), exponent: bool, suffix in prop::option::of(prop::sample::select(vec!['f', 'F', 'h', 'H', 'l', 'L']))) {
            let digits = if exponent { format!("{value:E}") } else { format!("{value:?}") };
            let text = suffix.map_or(digits.clone(), |suffix| format!("{digits}{suffix}"));
            let (read, found) = parse(text.as_bytes());
            prop_assert_eq!((read.to_bits(), found), (value.to_bits(), suffix.map(|suffix| suffix.to_ascii_lowercase())), "{}", text);
        }

        /// 整数の字句は、どの底でも書いた値に戻り、16 進と 8 進か接尾辞 u の数だけが符号を持たない。接尾辞の無い 33 ビットの数は収まらない。
        #[test]
        fn written_integers_are_read_back(value in prop_oneof![any::<u32>().prop_map(u64::from), 0..=0x3_0000_0000u64], base in 0..3u8, suffix in prop::sample::select(vec!["", "u", "l", "UL"])) {
            let text = match base {
                0 => format!("{value}{suffix}"),
                1 => format!("0x{value:x}{suffix}"),
                _ => format!("0{value:o}{suffix}"),
            };
            let short = u32::try_from(value & u64::from(u32::MAX)).ok();
            let fits = u32::try_from(value).is_ok() || !suffix.is_empty();
            // 0 は 8 進の頭だけなので、十進の 0 と同じに読む。
            let unsigned = suffix.contains(['u', 'U']) || suffix.is_empty() && base != 0 && !(base == 2 && value == 0);
            prop_assert_eq!(whole(text.as_bytes()), short.filter(|_| fits).map(|short| (short, unsigned)), "{}", text);
        }

        /// 知らせの行は、名前・行・列の範囲・種類・文の順。文字の範囲は一つの行の中だけで書き、警告を誤りにするときは初めの一度だけそう断る。
        #[test]
        fn reports_name_their_place([line, first, last] in [1..5000u32, 1..300u32, 1..300u32], below in 0..2u32, text in "[a-z ']{0,40}", number in 1000..5000u32, strict: bool, twice: bool) {
            let mut state = State::new(sealed(b""), "名.fx".as_bytes(), Vec::new(), false);
            if strict {
                state.warnings = Warnings::Strict;
            }
            let place = sake_shader::preprocess::Place { line, first, last_line: line.saturating_add(below), last, ..state.hash };
            let range = if below == 0 && last != first { format!("{first}-{last}") } else { first.to_string() };
            let head = format!("???.fx({line},{range}): ");
            let count = if twice { 2 } else { 1 };
            for _ in 0..count {
                state.report(place, &format!("warning X{number}"), &[text.as_bytes()]);
            }
            let warned = format!("{head}{} X{number}: {text}\n", if strict { "error" } else { "warning" }).repeat(count);
            let expected = if strict { format!("{head}error X3129: warning treated as error\n{warned}") } else { warned };
            prop_assert_eq!(String::from_utf8_lossy(&state.errors), expected);
            prop_assert_eq!(state.wrong, strict);
        }

        /// 4096 バイトに終わりの NUL と一緒に収まらない知らせは、種類ごとの決まった文に替わる。
        #[test]
        fn long_reports_are_replaced(length in prop_oneof![4060..4090usize, 0..6000usize], warning: bool) {
            let mut state = State::new(sealed(b""), b"a", Vec::new(), false);
            let (class, instead) = if warning { ("warning X1", "Unable to create warning string") } else { ("error X1", "Error creating error string") };
            let text = "x".repeat(length);
            let place = sake_shader::preprocess::Place { line: 1, first: 1, last_line: 1, last: 1, ..state.hash };
            state.report(place, class, &[text.as_bytes()]);
            let line = format!("a(1,1): {class}: {text}\n");
            let expected = if line.len() < 4096 { line.as_str() } else { instead };
            prop_assert_eq!(String::from_utf8_lossy(&state.errors), expected);
        }

        /// 止まった前処理の答えは、測っていない形だけを拒み、他はそのまま渡す。
        #[test]
        fn only_refusals_are_errors(case in 0..5u8) {
            let stop = match case {
                0 => Stop::Failed,
                1 => Stop::Invalid,
                2 => Stop::Long,
                3 => Stop::Refused(Refusal::TornString),
                _ => Stop::Refused(Refusal::EndlessMacro),
            };
            let expected = match case {
                0 => Ok(Verdict::Failed),
                1 => Ok(Verdict::Invalid),
                2 => Ok(Verdict::Long),
                3 => Err(Refusal::TornString),
                _ => Err(Refusal::EndlessMacro),
            };
            prop_assert_eq!(stopped(stop), expected);
        }
    }
}
