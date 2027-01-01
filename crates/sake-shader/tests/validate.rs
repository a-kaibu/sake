//! 組み立てと検査の性質: 組み立ての通した文は検査も通り、拒んだ文は理由を持つ。

#[cfg(test)]
mod validate {
    use proptest::prelude::*;
    use sake_shader::assemble::assemble;
    use sake_shader::validate::Stage;
    use sake_shader::validate::{Model, Program, Step, operands};

    /// 書く先か読む元。書いてあるかは選ばないので、通らない文もできる。
    fn register(names: &'static [&'static str], suffixes: &'static [&'static str]) -> impl Strategy<Value = String> {
        (prop::sample::select(names), prop::sample::select(suffixes)).prop_map(|(name, suffix)| format!("{name}{suffix}"))
    }

    /// 書く先の組。
    const TARGETS: &[&str] = &["r0", "r0", "r1"];
    /// 読む元の組。
    const SOURCES: &[&str] = &["c0", "c1", "v0", "t0", "r0", "c7", "t3", "r2"];

    /// 計算の行。
    fn line() -> impl Strategy<Value = String> {
        let target = register(TARGETS, &["", "", "", ".rgb", ".a", ".rgba"]);
        let source = || register(SOURCES, &["", "", "", ".a"]);
        (prop::sample::select(vec!["mov", "add", "sub", "mul", "dp3"]), target, source(), source()).prop_map(|(name, target, first, second)| if name == "mov" { format!("mov {target}, {first}\n") } else { format!("{name} {target}, {first}, {second}\n") })
    }

    fn program() -> impl Strategy<Value = String> {
        let defines = prop::collection::vec((0..3u8, prop::array::uniform4(-1.0f32..1.0)).prop_map(|(at, [x, y, z, w])| format!("def c{at}, {x:.3}, {y:.3}, {z:.3}, {w:.3}\n")), 0..2);
        let samples = prop::collection::vec((0..3u8).prop_map(|at| format!("tex t{at}\n")), 0..2);
        (defines, samples, prop::collection::vec(line(), 0..5)).prop_map(|(defines, samples, lines)| ["ps.1.0\n".to_owned(), defines.concat(), samples.concat(), "mov r0, c0\n".to_owned(), lines.concat()].concat())
    }

    /// 命令の列 `words` を一つずつ検査した答えと、終わりの答え。
    fn checked(model: Model, mut words: &[u32]) -> Option<(Vec<Step>, Step)> {
        let mut program = Program::new(model);
        let mut steps = Vec::new();
        while let Some(head) = words.first() {
            let length = usize::try_from(operands(model, *head)?).ok()?.checked_add(1)?;
            let (one, rest) = words.split_at_checked(length)?;
            steps.push(program.instruction(one));
            words = rest;
        }
        let end = program.finish();
        // 終わりの答えは覚えたことを見るだけなので、何度でも同じ。
        (end == program.finish()).then_some((steps, end))
    }

    /// 頂点シェーダーの一つの命令 `mov r0, c[index]`。
    fn load(model: Model, index: u32, relative: bool) -> [u32; 3] {
        let head = if model == Model::Vertex20 { 0x0200_0001 } else { 1 };
        [head, 0x800F_0000, 0xA0E4_0000 | index | if relative { 0x2000 } else { 0 }]
    }

    proptest! {
        /// 組み立ての通した文は、一つずつの検査でも誤りが無い。拒んだ文の知らせは、版の警告の後に誤りを持つ。
        #[test]
        fn assembled_programs_are_valid(text in program()) {
            let Ok(assembly) = assemble(text.as_bytes()) else { return Ok(()) };
            let lines = assembly.messages.lines().count();
            match assembly.outcome {
                Ok(words) => {
                    prop_assert_eq!(lines, 1);
                    let [version, body @ .., end] = words.as_slice() else { return Err(TestCaseError::fail("版と終わりの語")) };
                    prop_assert_eq!((*version, *end), (0xFFFF_0101, 0xFFFF));
                    let Some((steps, end)) = checked(Model::Pixel11, body) else { return Err(TestCaseError::fail("命令の区切り")) };
                    prop_assert!(steps.iter().chain([&end]).all(|step| *step == Step::Go(Vec::new())), "{} {:?} {:?}", text, steps, end);
                }
                Err(_) => prop_assert!(lines > 1, "{}", text),
            }
        }

        /// 装置の作れない頂点シェーダーは、c255 を超える定数を直に読む命令が一つでもあるもの。
        #[test]
        fn far_constants_are_beyond_the_device(two: bool, reads in prop::collection::vec(prop_oneof![0..256u32, 250..260u32, 0..2048u32], 0..5)) {
            let model = if two { Model::Vertex20 } else { Model::Vertex11 };
            let mut program = Program::new(model);
            let mut far = false;
            for index in reads {
                program.instruction(&load(model, index, false));
                far |= index > 255;
                prop_assert_eq!(program.beyond_device(), far);
            }
        }

        /// 相対の番地で読む定数は、どの番号でも装置の限りを超えたことにならない。
        #[test]
        fn moved_constants_are_within_the_device(index in 0..2048u32) {
            let mut program = Program::new(Model::Vertex11);
            program.instruction(&load(Model::Vertex11, index, true));
            prop_assert!(!program.beyond_device());
        }

        /// 段の値は版の語の段に合う方。
        #[test]
        fn the_stage_picks_its_side(word: u32, vertex: u32, pixel: u32) {
            if let Some(stage) = Stage::from_word(word) {
                prop_assert_eq!(stage.pick(vertex, pixel), if word >> 16 == 0xFFFE { vertex } else { pixel });
            }
        }

        /// 長さの合わない命令は測っていない。どんな語でも止まらない。
        #[test]
        fn torn_instructions_are_unmeasured(model in prop::sample::select(vec![Model::Vertex11, Model::Vertex20, Model::Vertex30, Model::Pixel11, Model::Pixel20, Model::Pixel30]), words in prop::collection::vec(prop_oneof![any::<u32>(), 0..0x60u32, (0..0x60u32, 0..6u32).prop_map(|(opcode, length)| length << 24 | opcode)], 0..7)) {
            let mut program = Program::new(model);
            let step = program.instruction(&words);
            let fits = words.split_first().is_some_and(|(head, given)| operands(model, *head).map(usize::try_from) == Some(Ok(given.len())));
            prop_assert!(fits || step == Step::Unmeasured);
        }
    }
}
