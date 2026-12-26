use super::{Kind, Mode, Parsed, parse};

/// どの開き方でも、旗の下の 2 ビットは読み書きの向きと合い、`r` の他は作る。
#[kani::proof]
fn flags_follow_the_mode() {
    let kind = match kani::any::<u8>() % 4 {
        0 => Kind::Read,
        1 => Kind::Write,
        2 => Kind::Exclusive,
        _ => Kind::Append,
    };
    let mode = Mode { kind, update: kani::any() };
    let flags = mode.flags();
    let direction = flags & 3;
    assert_eq!(mode.reads(), direction == 0 || direction == 2);
    assert_eq!(mode.writes(), direction == 1 || direction == 2);
    assert_eq!(flags & 0x200 != 0, kind != Kind::Read);
}

/// どの 3 バイトでも、先頭が `r`・`w`・`a` でないときだけ `EINVAL` で、`x` は `w` にだけ付く。
#[kani::proof]
#[kani::unwind(5)]
fn only_the_first_letter_is_invalid() {
    let text: [u8; 3] = kani::any();
    let parsed = parse(&text);
    assert_eq!(parsed == Parsed::Invalid, !matches!(text[0], b'r' | b'w' | b'a'));
    if let Parsed::Mode(mode) = parsed {
        assert!(mode.kind != Kind::Exclusive || text[0] == b'w');
    }
}
