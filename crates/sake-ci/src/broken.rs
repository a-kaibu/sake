//! 篩型の検査器が本物の誤りを見つけることの確認に使う、壊した写し: shift の回数 0 の早期の return を、起こらない条件 (count % 32 は
//! 32 にならない) に変えると、回数 0 で `count - 1` が本当に下へ桁あふれする。

/// 壊す写しのファイル。動かすと、このコンパイルが失敗する。
pub const ALU: &str = "crates/sake-cpu/src/alu/shifts.rs";
const SOURCE: &str = include_str!("../../sake-cpu/src/alu/shifts.rs");
/// 壊す関数の頭と、壊す前と後の行。
const HEAD: &str = "pub const fn shift(";
const FROM: &str = "    if count == 0 {\n";
const TO: &str = "    if count == 32 {\n";

/// `text` の初めの `needle` の後。無ければ空。
const fn after<'a>(mut text: &'a [u8], needle: &[u8]) -> &'a [u8] {
    while let Some((_, shorter)) = text.split_first() {
        let (mut here, mut wanted) = (text, needle);
        while let (Some((a, here_rest)), Some((b, wanted_rest))) = (here.split_first(), wanted.split_first()) {
            if *a != *b {
                break;
            }
            (here, wanted) = (here_rest, wanted_rest);
        }
        if wanted.is_empty() {
            return here;
        }
        text = shorter;
    }
    &[]
}

// 壊す行が `shift` の中に無くなる変更は、全てを検査する main の run でなく、PR の clippy で落とす。
const _: () = {
    let body = after(SOURCE.as_bytes(), HEAD.as_bytes());
    assert!(after(body, FROM.as_bytes()).len() > after(body, b"\n}\n").len(), "shifts.rs の shift の回数 0 の扱いが変わった");
};

/// `text` (`ALU` の中身) を壊したもの。`shift` が無ければ `None`。
#[must_use]
pub fn broken(text: &str) -> Option<String> {
    let (before, rest) = text.split_once(HEAD)?;
    Some(format!("{before}{HEAD}{}", rest.replacen(FROM, TO, 1)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_first_return_of_shift_is_broken() {
        let text = format!("fn a() {{\n{FROM}}}\n{HEAD}) {{\n{FROM}}}\nfn b() {{\n{FROM}}}\n");
        assert_eq!(broken(&text), Some(format!("fn a() {{\n{FROM}}}\n{HEAD}) {{\n{TO}}}\nfn b() {{\n{FROM}}}\n")));
        assert_eq!(broken("fn a() {}\n"), None);
        assert!(broken(SOURCE).is_some_and(|broken| broken != SOURCE));
    }
}
