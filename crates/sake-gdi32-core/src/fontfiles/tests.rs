use sake_winapi::encoding::Encoding;
use sake_winapi::args::{Ansi, Wide};
use proptest::prelude::*;
use sake_host::HostPath;
use sake_winapi::guest::{Guest, Va};

use super::*;
use crate::memfonts::tests::smallest_font;
use crate::palette::model::{Bytes, process, put};

const NAME: u32 = 0x1000;

fn path() -> FoldedPath {
    HostPath::new(Vec::new()).folded()
}

fn lent<'a>(registry: &'a mut Registry, public_added: &'a mut bool, memory: &'a mut Bytes) -> Fonting<'a> {
    Fonting { registry, public_added, guest: Guest::new(memory, process()) }
}

proptest! {
    /// NULL の名前は 0、空の名前は ERROR_INVALID_PARAMETER、あれば頼む。測っていない旗は拒む。
    #[test]
    fn names_are_checked_before_asking(flags in 0u32..0x30, first in 0u8..2) {
        let (mut registry, mut public_added, mut memory) = (Registry::default(), false, Bytes::default());
        put(&mut memory, NAME, &[first, 0]);
        let start = |registry: &mut Registry, public_added: &mut bool, memory: &mut Bytes, name: u32| {
            AddEx::<Wide>::start(lent(registry, public_added, memory), (Va::new(name), Flags(flags), Reserved(0)))
        };
        let measured = flags == 0 || flags == 0x10;
        let null = start(&mut registry, &mut public_added, &mut memory, 0).ok();
        prop_assert_eq!(null, measured.then(|| Step::Done(Answer::new(0))));
        let named = start(&mut registry, &mut public_added, &mut memory, NAME).ok();
        let empty = Step::Done(Answer::fail(WinError::INVALID_PARAMETER, 0));
        let asked = named.is_some_and(|step| matches!(step, Step::Ask(Wanted::Open { encoding: Encoding::Wide, .. }, Next::Register(_))));
        prop_assert_eq!(asked, measured && first != 0);
        if measured && first == 0 {
            prop_assert_eq!(named, Some(empty));
        }
        let narrow = Add::<Ansi>::start(lent(&mut registry, &mut public_added, &mut memory), (Va::new(NAME),)).ok();
        prop_assert_eq!(narrow.is_some_and(|step| matches!(step, Step::Ask(Wanted::Open { encoding: Encoding::Ansi, .. }, Next::Register(Scope::Public)))), first != 0);
        let remove = Remove::<Wide>::start(lent(&mut registry, &mut public_added, &mut memory), (Va::new(NAME),)).ok();
        prop_assert_eq!(remove.is_some_and(|step| matches!(step, Step::Ask(Wanted::Locate { .. }, Next::Remove(Scope::Public)))), first != 0);
        let remove_ex = RemoveEx::<Wide>::start(lent(&mut registry, &mut public_added, &mut memory), (Va::new(0), Flags(flags), Reserved(0))).ok();
        prop_assert_eq!(remove_ex.is_some(), measured);
    }

    /// 読んだフォントは登録し、ファイルを閉じてから数を答える。初めての旗の無い登録だけが ERROR_INSUFFICIENT_BUFFER。
    /// 外すのは登録の数だけ成り、無くなれば 0。
    #[test]
    fn registrations_answer_after_closing(cp932 in any::<bool>(), private in any::<bool>(), copies in 1u32..4) {
        let (mut registry, mut public_added, mut memory) = (Registry::default(), false, Bytes::default());
        let scope = if private { Scope::Private } else { Scope::Public };
        let count = if cp932 { 2 } else { 1 };
        for at in 0..copies {
            let data = smallest_font(cp932);
            let read = Got::Read { path: path(), file: FileKey::new(3), data };
            let step = Add::<Wide>::resume(lent(&mut registry, &mut public_added, &mut memory), Next::Register(scope), read).expect("登録");
            let error = if !private && at == 0 { WinError::INSUFFICIENT_BUFFER } else { WinError::FILE_NOT_FOUND };
            let Step::Ask(Wanted::Finish { file, .. }, next) = step else { return Err(TestCaseError::fail("閉じる頼み")) };
            prop_assert_eq!(file, FileKey::new(3));
            let done = Add::<Wide>::resume(lent(&mut registry, &mut public_added, &mut memory), next, Got::Done).expect("答え");
            prop_assert_eq!(done, Step::Done(Answer::fail(error, count)));
        }
        for at in 0..=copies {
            let removed = Remove::<Wide>::resume(lent(&mut registry, &mut public_added, &mut memory), Next::Remove(scope), Got::Located(path())).expect("外す");
            prop_assert_eq!(removed, Step::Done(Answer::fail(WinError::FILE_NOT_FOUND, u32::from(at < copies))));
        }
        let missing = Add::<Wide>::resume(lent(&mut registry, &mut public_added, &mut memory), Next::Register(scope), Got::Missing).expect("無い");
        prop_assert_eq!(missing, Step::Done(Answer::fail(WinError::FILE_NOT_FOUND, 0)));
        prop_assert!(Add::<Wide>::resume(lent(&mut registry, &mut public_added, &mut memory), Next::Register(scope), Got::Done).is_err());
    }
}
