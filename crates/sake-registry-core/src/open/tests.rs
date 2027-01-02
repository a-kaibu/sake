use crate::keys::Need;
use proptest::prelude::*;

use super::*;
use crate::create::{CREATED_NEW_KEY, OPENED_EXISTING_KEY, reg_create_key};
use crate::keys::{Ansi, Wide};
use crate::testing::{Machine, NAME, OUT, UNTOUCHED, USER};

/// `name` をキー `under` の下で開いた答えと、受け取ったハンドル。
fn opened(machine: &mut Machine, chars: Encoding, under: Hkey, name: &str) -> (u32, Hkey) {
    machine.set(OUT, UNTOUCHED);
    machine.spell(chars, NAME, name);
    let args = (under, NAME, Options(0), AccessMask(MAXIMUM_ALLOWED), HandleOut::narrow(OUT));
    let done = match chars {
        Encoding::Ansi => reg_open_key_ex::<Ansi>(machine.keys(), args),
        Encoding::Wide => reg_open_key_ex::<Wide>(machine.keys(), args),
    };
    (done.unwrap().value, Hkey(machine.word(OUT)))
}

proptest! {
    /// 作ったキーは途中のキーも含めて、どの版でも、どの大文字と小文字でも開ける。作っていない名前は無い。
    #[test]
    fn a_created_key_opens_by_any_spelling(path in prop::collection::vec("[a-c]{1,3}", 1..4), other in "[d-f]{1,3}", wide: bool) {
        let mut machine = Machine::new();
        let base = machine.base();
        let chars = if wide { Encoding::Wide } else { Encoding::Ansi };
        let name = path.join("\\");
        let (key, disposition) = machine.create(base, &name, 0);
        prop_assert_eq!(disposition, CREATED_NEW_KEY);
        let again = machine.create(base, &name.to_ascii_uppercase(), 0);
        prop_assert_eq!(again.1, OPENED_EXISTING_KEY);
        let expected = machine.keys().lookup(key, Need::Nothing).unwrap().unwrap().at.id();
        let mut under = base;
        for part in &path {
            let (done, next) = opened(&mut machine, chars, under, &format!("{}\\", part.to_ascii_uppercase()));
            prop_assert_eq!(done, 0);
            under = next;
        }
        prop_assert_eq!(machine.keys().lookup(under, Need::Nothing).unwrap().unwrap().at.id(), expected);
        prop_assert_eq!(opened(&mut machine, chars, key, &other), (WinError::FILE_NOT_FOUND.number(), Hkey(0)));
        prop_assert_eq!(opened(&mut machine, chars, Hkey(3), &name), (WinError::INVALID_HANDLE.number(), Hkey(0)));
        prop_assert_eq!(opened(&mut machine, Encoding::Ansi, key, "\\x"), (WinError::BAD_PATHNAME.number(), Hkey(0)));
    }

    /// 古い関数の空の名前: 開くのは同じハンドルを返し、作るのは予め決まったキーだけが同じハンドルを返す。
    #[test]
    fn an_empty_name_keeps_the_handle(null: bool, root: bool) {
        let mut machine = Machine::new();
        let base = machine.base();
        let (made, _) = machine.create(base, "a", 0);
        let key = if root { USER } else { made };
        machine.spell(Encoding::Ansi, NAME, "");
        let args = (key, if null { Va::new(0) } else { NAME }, HandleOut::narrow(OUT));
        machine.set(OUT, UNTOUCHED);
        let done = reg_create_key::<Ansi>(machine.keys(), args).unwrap().value;
        prop_assert_eq!((done, machine.word(OUT)), if root { (0, key.0) } else { (1010, UNTOUCHED) });
        prop_assert_eq!(reg_open_key::<Ansi>(machine.keys(), args).unwrap().value, 0);
        prop_assert_eq!(machine.word(OUT), key.0);
    }
}
