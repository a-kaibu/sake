use proptest::prelude::*;

use super::*;

fn words(text: &[&str]) -> Vec<String> {
    text.iter().map(|word| (*word).to_owned()).collect()
}

#[test]
fn a_script_is_read_up_to_the_program() {
    let given = words(&["-c", "set edit \"\"", "-c", "type", "-c", "click button \"Convert\"", "-c", "read #4", "app", "-c"]);
    let read = script(&given).unwrap();
    assert_eq!(read.command, words(&["app", "-c"]));
    let edit = selector("edit \"\"").unwrap();
    let button = selector("button \"Convert\"").unwrap();
    assert_eq!(read.steps, vec![Instruction::SetLine(edit), Instruction::TypeLine, Instruction::Act(Action::Click(button)), Instruction::Read(selector("#4").unwrap())]);
    for wrong in [&["app"][..], &["-c", "tree", "app"], &["-c", "type"], &["-c"]] {
        assert!(script(&words(wrong)).is_err(), "{wrong:?}");
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// どこで区切って届いても、行は同じに分かれる。
    #[test]
    fn lines_do_not_depend_on_how_the_input_arrives(lines in proptest::collection::vec("[a-z ]{0,5}", 0..5), tail in "[a-z]{0,3}", cut in 1usize..7) {
        let mut all: Vec<u8> = lines.iter().flat_map(|line| line.bytes().chain(*b"\r\n")).collect();
        all.extend_from_slice(tail.as_bytes());
        let mut split = Lines::default();
        let mut found = Vec::new();
        for piece in all.chunks(cut) {
            split.push(piece);
            while let Next::Line(line) = split.next() {
                found.push(line);
            }
        }
        split.ended = true;
        while let Next::Line(line) = split.next() {
            found.push(line);
        }
        let mut expected: Vec<Vec<u8>> = lines.iter().map(|line| line.clone().into_bytes()).collect();
        if !tail.is_empty() {
            expected.push(tail.into_bytes());
        }
        prop_assert_eq!(found, expected);
        prop_assert_eq!(split.next(), Next::Done);
    }
}
