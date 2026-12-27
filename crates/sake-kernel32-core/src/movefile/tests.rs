use proptest::prelude::*;
use sake_winapi::error::WinError;

use super::call::Postponed;
use super::{Given, Marked, Names, Verdict, appended, pending, verdict};

fn given() -> impl Strategy<Value = Given> {
    prop::sample::select(vec![Given::Null, Given::Empty, Given::Named])
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

proptest! {
    /// 予定に足すのは、管理者に上げたプロセスの、元の名前のある再起動の指定だけ。先が NULL なら消す予定で、置き換えは付かない。
    #[test]
    fn only_an_elevated_delay_postpones(flags in 0u32..0x200, from in given(), to in given(), elevated: bool) {
        match verdict(flags, Names { from, to }, elevated) {
            Some(Verdict::Postpone { delete, replace }) => {
                prop_assert!(elevated && flags & 4 != 0 && from == Given::Named && to != Given::Empty);
                prop_assert_eq!(delete, to == Given::Null);
                prop_assert!(!(delete && replace));
            }
            Some(Verdict::Immediate) => prop_assert!(flags & 4 == 0),
            Some(Verdict::Refuse(WinError::ACCESS_DENIED)) => prop_assert!(!elevated && flags & 4 != 0),
            Some(Verdict::Refuse(_)) | None => {}
        }
    }

    /// 名前の前には在るかの印と NT の道筋の頭が付き、置き換えは先にだけ `!` が付く。
    #[test]
    fn entries_carry_their_marks(path in r"C:\\[a-z]{1,8}", present: bool, parent: bool, replace: bool) {
        let made = pending(Marked { path: &path, present }, Some(Marked { path: &path, present: parent }), replace);
        let mark = |there: bool| if there { "*1" } else { "*2" };
        let bang = if replace { "!" } else { "" };
        prop_assert_eq!(made.source, wide(&format!("{}\\??\\{path}", mark(present))));
        prop_assert_eq!(made.target, wide(&format!("{}{bang}\\??\\{path}", mark(parent))));
        let alone = pending(Marked { path: &path, present }, None, replace);
        prop_assert!(alone.target.is_empty());
    }

    /// 足すたびに、前の値の文字列はそのままで、元と先の二つが終わりに増える。
    #[test]
    fn appending_keeps_the_earlier_entries(paths in prop::collection::vec((r"C:\\[a-z]{1,8}", any::<bool>()), 1..5)) {
        let mut value = Vec::new();
        let mut expected: Vec<Vec<u16>> = Vec::new();
        for (path, delete) in &paths {
            let made = pending(Marked { path, present: true }, (!delete).then_some(Marked { path, present: true }), false);
            value = appended(&value, &made);
            expected.push(made.source);
            expected.push(made.target);
            let mut strings: Vec<Vec<u16>> = value.split(|&unit| unit == 0).map(<[u16]>::to_vec).collect();
            prop_assert_eq!(strings.pop(), Some(Vec::new()));
            prop_assert_eq!(strings.pop(), Some(Vec::new()));
            prop_assert_eq!(&strings, &expected);
        }
    }

    /// 無いファイルを消す予定だけが、最後のエラーを変えない。
    #[test]
    fn only_deleting_a_missing_file_keeps_the_error(delete: bool, present: bool) {
        let postponed = Postponed { delete };
        prop_assert_eq!(postponed.answer(present).error.is_none(), delete && !present);
    }
}
