//! 準備の順の性質。

use super::{First, Work};

/// 任意の仕事。
fn any_work() -> Work {
    match kani::any::<u8>() {
        0 => Work::Throw,
        1 => Work::Format,
        2 => Work::Params,
        3 => Work::Monitor,
        4 => Work::Design,
        5 => Work::Fallback,
        6 => Work::Private,
        7 => Work::Shaping,
        _ => Work::Table,
    }
}

/// 任意の四つの仕事の後の五つ目が最後のエラーを 0 にするのは、その準備を済ませる仕事が前に無いときだけ。
#[kani::proof]
#[kani::unwind(5)]
fn dwrite_first_works() {
    let mut first = First::default();
    let last = any_work();
    let mut prepared = false;
    for _ in 0..4 {
        let work = any_work();
        first.does(work);
        prepared |= work == last || (work == Work::Format && last == Work::Throw) || (work == Work::Monitor && last == Work::Params) || (work == Work::Table && last == Work::Design);
    }
    assert_eq!(first.does(last), !prepared);
    assert!(!first.does(last));
}
