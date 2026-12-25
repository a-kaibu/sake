use proptest::prelude::*;

use super::{Code, Ending, Goal, Line, Opening, Order, Reach, Track, Unit, Wrong, split};

fn read(text: &str) -> (String, Result<Order, Wrong>, Ending) {
    let line = Line::read(text).unwrap();
    (line.name, line.order, line.ending)
}

const NOW: Ending = Ending { wait: false, notify: false };

/// 引用符の中の空白は名前の一部で、続く空白は一つの区切り。
#[test]
fn quoted_names_keep_their_spaces() {
    assert_eq!(split("  open  \"a b.wav\" alias \"x y\" "), Some(["open", "a b.wav", "alias", "x y"].map(str::to_owned).to_vec()));
    assert_eq!(split("open \"a b"), None);
    assert_eq!(split(""), Some(Vec::new()));
}

/// 動詞・名前・旗・終わり方を読む。
#[test]
fn the_words_of_a_command_are_read() {
    let opening = Opening { kind: Some("WaveAudio".to_owned()), alias: Some("Se".to_owned()) };
    assert_eq!(read("OPEN A.wav TYPE WaveAudio Alias Se Wait"), ("A.wav".to_owned(), Ok(Order::Open(opening)), Ending { wait: true, notify: false }));
    assert_eq!(read("play se from 50 to 100 notify"), ("se".to_owned(), Ok(Order::Play(Reach { from: Some(50), to: Some(100) })), Ending { wait: false, notify: true }));
    assert_eq!(read("play se repeat").1, Err(Wrong::Code(Code::UnrecognizedKeyword)));
    assert_eq!(read("seek se to end"), ("se".to_owned(), Ok(Order::Seek(Goal::End)), NOW));
    assert_eq!(read("set se time format ms").1, Ok(Order::SetUnit(Unit::Millis)));
    assert_eq!(read("set se time format tmsf").1, Err(Wrong::Code(Code::BadConstant)));
    assert_eq!(read("status se length track 1").1, Ok(Order::Status(1, Track::Number(1))));
    assert_eq!(read("status se start position").1, Ok(Order::Status(2, Track::Start)));
    assert_eq!(read("status se bogus").1, Err(Wrong::Code(Code::BadConstant)));
    assert_eq!(Line::read(""), Err(Wrong::Code(Code::MissingCommand)));
    assert_eq!(Line::read("bogus se"), Err(Wrong::Code(Code::UnrecognizedCommand)));
    assert_eq!(Line::read("play"), Err(Wrong::Code(Code::MissingDeviceName)));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// どんな文字列でも止まらずに答える。
    #[test]
    fn any_text_is_answered(text in "\\PC{0,60}") {
        drop(Line::read(&text));
    }

    /// 動詞と旗は大文字と小文字を区別せず、終わり方の旗は並びの順に依らず、名前と値はそのまま。
    #[test]
    fn verbs_and_flags_ignore_case(name in "[a-zA-Z0-9_.]{1,12}", from in any::<u32>(), to in any::<u32>(), upper in any::<bool>(), swapped in any::<bool>()) {
        let case = |word: &str| if upper { word.to_ascii_uppercase() } else { word.to_owned() };
        let tail = if swapped { ["notify", "wait"] } else { ["wait", "notify"] };
        let text = format!("{} {name} {} {from} {} {to} {} {}", case("play"), case("from"), case("to"), case(tail[0]), case(tail[1]));
        let line = Line::read(&text).map_err(|wrong| TestCaseError::fail(format!("{wrong:?}")))?;
        prop_assert_eq!(line.name, name);
        prop_assert_eq!(line.order, Ok(Order::Play(Reach { from: Some(from), to: Some(to) })));
        prop_assert_eq!(line.ending, Ending { wait: true, notify: true });
    }
}
