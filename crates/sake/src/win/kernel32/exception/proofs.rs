//! 未処理の例外の関数の答えの証明。

/// UnhandledExceptionFilter の答えは -1 か 1 だけで、-1 は関数が -1 を答えたときだけ。任意の答え。
#[kani::proof]
#[kani::unwind(1)]
fn unhandled_filter_answer() {
    let value: i32 = kani::any();
    let answer = super::unhandled(value.cast_unsigned()).cast_signed();
    assert_eq!(answer, if value == -1 { -1 } else { 1 });
}
