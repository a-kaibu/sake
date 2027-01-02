//! 資格情報の関数の性質。Windows との照合は guest/credstore.c・guest/credmarshal.c の縦断試験。

use sake_winapi::word::Word;
use sake_winapi::encoding::Encoding;
use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;
use sake_winapi::alloc::{Blocks, SoleHeap};
use sake_winapi::args::Number;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::{CredentialAt, TargetInformationAt, WordOut};
use sake_winapi::step::{Answer, Halt};

use super::listing::{cred_enumerate_a, cred_enumerate_w, cred_read_domain_credentials_a, cred_read_domain_credentials_w};
use super::marshaling::{
    cred_free, cred_get_session_types, cred_is_marshaled_credential_a, cred_is_marshaled_credential_w, cred_marshal_credential_a, cred_marshal_credential_w,
    cred_unmarshal_credential_a, cred_unmarshal_credential_w,
};
use super::storing::{cred_delete_a, cred_delete_w, cred_read_a, cred_read_w, cred_write_a, cred_write_w};
use super::{DONE, Vault};
use crate::marshal;
use crate::store::Store;
use crate::store::image::{Credential, image};

const OUT: Va = Va::new(0x40);
const COUNT: Va = Va::new(0x44);
const NAME: Va = Va::new(0x100);
const PLACE: u32 = 0x400;
/// 触れない番地。
const FAR: Va = Va::new(0xFFFF_0000);
const NOW: u64 = 0x01DC_0000_1234_5678;

struct Model {
    heap: SoleHeap,
    store: Store,
    word: Word,
}

impl Model {
    fn new(word: Word) -> Self {
        Self { heap: SoleHeap::new(), store: Store::default(), word }
    }

    fn out(&mut self) -> u32 {
        let [at] = self.heap.guest().words(OUT).unwrap();
        at
    }

    /// 番地 `at` のブロックの中身。
    fn block(&self, at: u32) -> Vec<u8> {
        let size = self.heap.blocks.get(&at).copied().unwrap();
        self.heap.read(Va::new(at), size)
    }

    fn write(&mut self, chars: Encoding, credential: &Credential) -> Result<Answer, Halt> {
        let bytes = image(PLACE, core::slice::from_ref(credential), false, self.word).unwrap();
        self.heap.guest().write(Va::new(PLACE), &bytes).unwrap();
        let args = (CredentialAt::narrow(Va::new(PLACE)), Number(0));
        if chars == Encoding::Wide { cred_write_w(self, args) } else { cred_write_a(self, args) }
    }

    fn read(&mut self, chars: Encoding, out: Va) -> Result<Answer, Halt> {
        let args = (NAME, Number(1), Number(0), WordOut::narrow(out));
        if chars == Encoding::Wide { cred_read_w(self, args) } else { cred_read_a(self, args) }
    }

    fn delete(&mut self, chars: Encoding, name: Va) -> Result<Answer, Halt> {
        let args = (name, Number(1), Number(0));
        if chars == Encoding::Wide { cred_delete_w(self, args) } else { cred_delete_a(self, args) }
    }
}

impl Vault for &mut Model {
    fn blocks(&mut self) -> &mut dyn Blocks {
        &mut self.heap
    }

    fn store(&mut self) -> &mut Store {
        &mut self.store
    }

    fn code_page(&self) -> CodePage {
        CodePage::Western
    }

    fn word(&self) -> Word {
        self.word
    }

    fn now(&mut self) -> u64 {
        NOW
    }
}

fn chars() -> impl Strategy<Value = Encoding> {
    prop_oneof![Just(Encoding::Ansi), Just(Encoding::Wide)]
}

fn failed(error: WinError) -> Result<Answer, Halt> {
    Ok(Answer::fail(error, 0))
}

/// 汎用の資格情報。
fn generic(chars: Encoding, target: &str, comment: Option<&str>, blob: Vec<u8>) -> Credential {
    Credential {
        flags: 0,
        kind: 1,
        target: chars.spelled(target),
        comment: comment.map(|comment| chars.spelled(comment)),
        written: NOW,
        blob,
        persist: 2,
        attributes: Vec::new(),
        alias: None,
        user: Some(chars.spelled("someone")),
    }
}

proptest! {
    /// 書いた資格情報は、同じ形で読めば同じ構造体になり、消せば無い。
    #[test]
    fn what_is_written_is_read_back(chars in chars(), word in prop::sample::select(&Word::EACH), target in "[a-z]{1,8}", comment in proptest::option::of("[ -~]{1,20}"), blob in prop::collection::vec(any::<u8>(), 0..40)) {
        let mut model = Model::new(word);
        let credential = generic(chars, &target, comment.as_deref(), blob);
        prop_assert_eq!(model.write(chars, &credential), Ok(DONE));
        model.heap.guest().write(NAME, &chars.spelled(&target)).unwrap();
        prop_assert_eq!(model.read(chars, OUT), Ok(DONE));
        let at = model.out();
        prop_assert_eq!(Some(model.block(at)), image(at, &[credential], false, word));
        prop_assert_eq!(cred_free(&mut model.heap, (Va::new(at),)), Ok(Answer::new(0)));
        prop_assert_eq!(model.read(chars, FAR), failed(WinError::INVALID_PARAMETER));
        prop_assert!(model.heap.blocks.is_empty());
        prop_assert_eq!(model.delete(chars, NAME), Ok(DONE));
        prop_assert_eq!(model.read(chars, OUT), failed(WinError::code::<1168>()));
    }

    /// 触れない引数は例外にならず、置き場も受け取り先も変えない。
    #[test]
    fn untouchable_arguments_are_bad_parameters(chars in chars(), word in prop::sample::select(&Word::EACH)) {
        let mut model = Model::new(word);
        let bad = failed(WinError::INVALID_PARAMETER);
        for at in [Va::new(0), FAR] {
            let args = (CredentialAt::narrow(at), Number(0));
            prop_assert_eq!(if chars == Encoding::Wide { cred_write_w(&mut model, args) } else { cred_write_a(&mut model, args) }, bad);
        }
        prop_assert_eq!(model.delete(chars, FAR), bad);
        model.heap.guest().write(NAME, &chars.spelled("name")).unwrap();
        prop_assert_eq!(model.read(chars, Va::new(0)), bad);
        prop_assert_eq!(&model.store, &Store::default());
        prop_assert_eq!(cred_free(&mut model.heap, (FAR,)), Ok(Answer::fail(WinError::FREED_UNREADABLE, FAR.get())));
        prop_assert!(matches!(cred_free(&mut model.heap, (NAME,)), Err(Halt::Refused(_))));
    }

    /// 書いた資格情報は書いた数だけ並び、無ければ受け取り先は 0 のまま。
    #[test]
    fn every_written_credential_is_listed(chars in chars(), word in prop::sample::select(&Word::EACH), targets in prop::collection::btree_set("[a-z]{1,6}", 0..5)) {
        let mut model = Model::new(word);
        for target in &targets {
            prop_assert_eq!(model.write(chars, &generic(chars, target, None, vec![1])), Ok(DONE));
        }
        let args = (Va::new(0), Number(0), COUNT, WordOut::narrow(OUT));
        let done = if chars == Encoding::Wide { cred_enumerate_w(&mut model, args) } else { cred_enumerate_a(&mut model, args) };
        let count = u32::try_from(targets.len()).unwrap();
        prop_assert_eq!(model.heap.guest().words(COUNT), Ok([count]));
        let at = model.out();
        if count == 0 {
            prop_assert_eq!((done, at), (failed(WinError::code::<1168>()), 0));
        } else {
            prop_assert_eq!(done, Ok(DONE));
            let bytes = model.block(at);
            let first = bytes.first_chunk::<4>().map(|four| u32::from_le_bytes(*four));
            prop_assert_eq!(first, count.checked_mul(if word.is_wide() { 8 } else { 4 }).and_then(|table| at.checked_add(table)));
        }
        // 汎用の資格情報は domain の問いに出ない。
        model.heap.guest().write(NAME, &chars.spelled("server")).unwrap();
        model.heap.guest().write_words(Va::new(PLACE), &[NAME.get(), 0]).unwrap();
        let args = (TargetInformationAt::narrow(Va::new(PLACE)), Number(0), COUNT, WordOut::narrow(OUT));
        let done = if chars == Encoding::Wide { cred_read_domain_credentials_w(&mut model, args) } else { cred_read_domain_credentials_a(&mut model, args) };
        prop_assert_eq!((done, model.heap.guest().words(COUNT), model.out()), (failed(WinError::code::<1168>()), Ok([0]), 0));
    }

    /// 証明書とバイトの並びは、名前に直して戻せば同じ構造体になる。
    #[test]
    fn a_credential_goes_through_its_name(chars in chars(), word in prop::sample::select(&Word::EACH), hash: [u8; 20], blob in prop::collection::vec(any::<u8>(), 1..40), user in "[a-z]{1,8}", which in 0usize..3) {
        let mut model = Model::new(word);
        let units: Vec<u16> = user.encode_utf16().collect();
        let (kind, credential) = match which {
            0 => (1, marshal::Credential::Cert(hash)),
            1 => (2, marshal::Credential::UsernameTarget(units)),
            _ => (5, marshal::Credential::SystemBlob(blob)),
        };
        model.heap.guest().write(Va::new(PLACE), &credential.stored(PLACE, word).unwrap()).unwrap();
        let args = (Number(kind), Va::new(PLACE), WordOut::narrow(OUT));
        let done = if chars == Encoding::Wide { cred_marshal_credential_w(&mut model, args) } else { cred_marshal_credential_a(&mut model, args) };
        prop_assert_eq!(done, Ok(Answer::new(1)));
        let name = Va::new(model.out());
        let args = (name, COUNT, WordOut::narrow(OUT));
        let done = if chars == Encoding::Wide { cred_unmarshal_credential_w(&mut model, args) } else { cred_unmarshal_credential_a(&mut model, args) };
        prop_assert_eq!(done, Ok(Answer::new(1)));
        prop_assert_eq!(model.heap.guest().words(COUNT), Ok([kind]));
        let at = model.out();
        prop_assert_eq!(Some(model.block(at)), credential.stored(at, word));
        prop_assert_eq!(cred_free(&mut model.heap, (Va::new(at),)), Ok(Answer::new(0)));
        prop_assert_eq!(cred_free(&mut model.heap, (name,)), Ok(Answer::new(0)));
        prop_assert!(model.heap.blocks.is_empty());
    }

    /// 印の無い名前は資格情報にならず、触れない名前は A 版では名前が無いのと同じ、W 版では止まる。
    #[test]
    fn a_broken_name_has_no_credential(chars in chars(), text in "[a-z]{0,12}", far: bool) {
        let mut model = Model::new(Word::Narrow);
        model.heap.guest().write(NAME, &chars.spelled(&text)).unwrap();
        let name = if far { FAR } else { NAME };
        let args = (name, COUNT, WordOut::narrow(OUT));
        let (asked, read) = if chars == Encoding::Wide {
            (cred_is_marshaled_credential_w(&mut model, (name,)), cred_unmarshal_credential_w(&mut model, args))
        } else {
            (cred_is_marshaled_credential_a(&mut model, (name,)), cred_unmarshal_credential_a(&mut model, args))
        };
        if far && chars == Encoding::Wide {
            prop_assert!(matches!((asked, read), (Err(Halt::Fault(_)), Err(Halt::Fault(_)))));
        } else {
            let bad = failed(WinError::INVALID_PARAMETER);
            prop_assert_eq!((asked, read), (bad, bad));
            prop_assert_eq!((model.heap.guest().words(COUNT), model.out()), (Ok([0xCCCC_CCCC]), 0));
        }
    }

    /// 頼んだ数だけを書き、その後ろには触れない。
    #[test]
    fn session_types_fill_the_array(count in 0u32..20) {
        let mut heap = SoleHeap::new();
        prop_assert_eq!(cred_get_session_types(heap.guest(), (Number(count), Va::new(0))), failed(WinError::code::<1780>()));
        prop_assert_eq!(cred_get_session_types(heap.guest(), (Number(count), OUT)), Ok(DONE));
        let words: [u32; 21] = heap.guest().words(OUT).unwrap();
        for (index, word) in (0u32..).zip(words) {
            let expected = if index >= count { 0xCCCC_CCCC } else if (1..7).contains(&index) { 3 } else { 0 };
            prop_assert_eq!(word, expected);
        }
    }
}
