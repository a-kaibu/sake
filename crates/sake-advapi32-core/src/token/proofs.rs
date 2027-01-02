//! トークンの権利・複製・問いの答えの Kani の検証。

use super::{Answer, Asked, Duplicate, Kind, KindNumber, Label, Level, LevelNumber, Question, Refusal, Rights, ThreadRights, Token, Worn};
use sake_winapi::word::Word;

/// どれかの水準。
fn level() -> Level {
    match kani::any::<u8>() % 4 {
        0 => Level::Anonymous,
        1 => Level::Identification,
        2 => Level::Impersonation,
        _ => Level::Delegation,
    }
}

/// どれかのトークン。
fn token() -> Token {
    let kind = if kani::any() { Kind::Primary } else { Kind::Impersonation(level()) };
    Token { rights: Rights::granted(kani::any()), kind }
}

/// 水準の番号は往復し、スレッドが持てるのはなりすましと委任だけ。
#[kani::proof]
fn token_levels() {
    let level = level();
    match Worn::at(level) {
        Some(worn) => assert_eq!(worn.level(), level),
        None => assert!(level.number() < 2),
    }
}

/// 読み替えた権利に総称の権利は残らず、0 を渡した複製は元の権利を持つ。
#[kani::proof]
fn token_rights() {
    let asked: u32 = kani::any();
    let rights = Rights::granted(asked);
    let source = Rights::granted(kani::any());
    assert_eq!(Asked(asked).over(source), if asked == 0 { source } else { rights });
}

/// 複製は権利と水準を超えない。
#[kani::proof]
fn token_duplicate() {
    let (number, kind): (u32, u32) = (kani::any(), kani::any());
    let requested = Duplicate::requested(LevelNumber(number), KindNumber(kind));
    if !matches!(kind, 1 | 2) {
        assert_eq!(requested, Err(Refusal::Parameter));
    } else if number > 3 {
        assert_eq!(requested, Err(Refusal::Level));
    }
    let Ok(requested) = requested else { return };
    let source = token();
    match requested.of(source) {
        Ok(made) => {
            assert!(source.rights.duplicate());
            match (source.kind, made) {
                (Kind::Impersonation(held), Kind::Impersonation(got)) => assert!(got <= held),
                (Kind::Impersonation(held), Kind::Primary) => assert!(held >= Level::Impersonation),
                (Kind::Primary, _) => {}
            }
        }
        Err(refusal) => assert!(refusal == Refusal::Denied || (refusal == Refusal::Level && source.kind != Kind::Primary)),
    }
}

/// スレッドのトークンはなりすましていて権利を求めたときだけ開く。
#[kani::proof]
fn token_thread() {
    let asked: u32 = kani::any();
    let worn = if kani::any() { None } else if kani::any() { Some(Worn::Impersonation) } else { Some(Worn::Delegation) };
    assert_eq!(Asked(asked).open(worn).is_ok(), worn.is_some() && asked != 0);
    let rights: u32 = kani::any();
    assert_eq!(ThreadRights(rights).opens_token(), rights & 0x40 != 0 || rights & 0x800 != 0);
}

/// 権利の無い問いは拒み、足りない大きさは値を返さない。
#[kani::proof]
fn token_answers() {
    let token = token();
    let question = Question { class: kani::any(), length: kani::any(), elevated: kani::any(), word: if kani::any() { Word::Narrow } else { Word::Wide } };
    match token.answer(question) {
        None => assert!(!matches!(question.class, 8 | 9 | 18 | 20 | 25)),
        Some(Answer::Denied) => assert!(!token.rights.query()),
        Some(Answer::NotImpersonation) => assert!(question.class == 9 && token.kind == Kind::Primary),
        Some(Answer::Value(_)) => assert!(question.length >= 4),
        Some(Answer::Label(_)) => assert!(question.class == 25 && question.length >= Label::len(question.word)),
        Some(Answer::Short(needed)) => assert!(question.length < needed),
    }
}

/// どの置き場と水準でも、SID の番地は置き場の 8 バイト先で、SID は版 1・部分 1 つ・権限 16 (S-1-16-水準)。
#[kani::proof]
fn token_label() {
    let label = Label { buffer: kani::any(), level: kani::any() };
    let [sid, attributes, head, tail, part] = label.words();
    assert_eq!(sid.wrapping_sub(label.buffer), 8);
    assert_eq!(attributes, 0x60);
    assert_eq!((head & 0xFF, head >> 8 & 0xFF, head >> 16), (1, 1, 0));
    assert_eq!(tail.swap_bytes(), 16);
    assert_eq!(part, label.level);
}
