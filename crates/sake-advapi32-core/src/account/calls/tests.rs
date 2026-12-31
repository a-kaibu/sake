use sake_winapi::encoding::Encoding;
use proptest::prelude::*;
use sake_winapi::alloc::SoleHeap;
use sake_winapi::args::Psid;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::Answer;

use crate::account::text::name_at;
use super::{NONE_MAPPED, lookup_account_name_a, lookup_account_name_w, lookup_account_sid_a, lookup_account_sid_w, lookup_privilege_name_a, lookup_privilege_name_w};
use crate::account::{ACCOUNTS, Account};
use crate::privilege;

const NONE: Va = Va::new(0);
const SID: u32 = 0x100;
const SID_SIZE: Va = Va::new(0x40);
const NAME: Va = Va::new(0x200);
const NAME_SIZE: Va = Va::new(0x44);
const DOMAIN: Va = Va::new(0x300);
const DOMAIN_SIZE: Va = Va::new(0x48);
const KIND: Va = Va::new(0x4C);

fn len(text: &str) -> u32 {
    u32::try_from(text.len()).unwrap()
}

fn word(heap: &mut SoleHeap, at: Va) -> u32 {
    let [value] = heap.guest().words(at).unwrap();
    value
}

proptest! {
    /// 知っている SID は名前と領域になり、その組で引けば同じ種類の持ち主の SID が戻る。足りない入れ物には要る大きさだけを書く。
    #[test]
    fn an_account_goes_through_its_sid(account in prop::sample::select(ACCOUNTS.iter().collect::<Vec<&Account>>()), wide: bool, name_room in 0u32..60, domain_room in 0u32..60) {
        let chars = if wide { Encoding::Wide } else { Encoding::Ansi };
        let mut heap = SoleHeap::new();
        heap.guest().write(Va::new(SID), &account.sid()).unwrap();
        heap.guest().write_words(NAME_SIZE, &[name_room, domain_room]).unwrap();
        let by_sid = if wide { lookup_account_sid_w } else { lookup_account_sid_a };
        let args = (NONE, Psid(SID), NAME, NAME_SIZE, DOMAIN, DOMAIN_SIZE, KIND);
        let mut done = by_sid(&mut heap, args).unwrap();
        if name_room <= len(account.name) || domain_room <= len(account.domain) {
            prop_assert_eq!(done, Answer::fail(WinError::INSUFFICIENT_BUFFER, 0));
            prop_assert_eq!(heap.read(NAME, 4), vec![0xCC; 4]);
            done = by_sid(&mut heap, args).unwrap();
        }
        prop_assert_eq!(done, Answer::new(1));
        prop_assert_eq!((word(&mut heap, NAME_SIZE), word(&mut heap, DOMAIN_SIZE)), (len(account.name), len(account.domain)));
        prop_assert_eq!(word(&mut heap, KIND), account.kind.code());
        prop_assert_eq!(name_at(chars, &mut heap.guest(), NAME).unwrap(), Some(account.name.to_owned()));
        prop_assert_eq!(name_at(chars, &mut heap.guest(), DOMAIN).unwrap(), Some(account.domain.to_owned()));

        let full = format!("{}\\{}", account.domain, account.name);
        let found = Account::by_name(&full);
        heap.guest().write(NAME, &chars.spelled(&full)).unwrap();
        heap.guest().write_words(SID_SIZE, &[0]).unwrap();
        let by_name = if wide { lookup_account_name_w } else { lookup_account_name_a };
        let args = (NONE, NAME, Psid(SID), SID_SIZE, DOMAIN, DOMAIN_SIZE, KIND);
        let Some(found) = found else {
            prop_assert_eq!(by_name(&mut heap, args), Ok(Answer::fail(NONE_MAPPED, 0)));
            prop_assert_eq!(word(&mut heap, SID_SIZE), 0);
            return Ok(());
        };
        prop_assert_eq!(by_name(&mut heap, args), Ok(Answer::fail(WinError::INSUFFICIENT_BUFFER, 0)));
        prop_assert_eq!(by_name(&mut heap, args), Ok(Answer::new(1)));
        let size = word(&mut heap, SID_SIZE);
        prop_assert_eq!(heap.read(Va::new(SID), size), found.sid());
        prop_assert_eq!(word(&mut heap, KIND), found.kind.code());
    }

    /// 特権の番号だけに名前があり、上の半分が 0 でない番号には無い。
    #[test]
    fn a_privilege_is_named(low in 0u32..50, high in 0u32..2, room in 0u32..60, wide: bool) {
        let chars = if wide { Encoding::Wide } else { Encoding::Ansi };
        let mut heap = SoleHeap::new();
        heap.guest().write_words(KIND, &[low, high]).unwrap();
        heap.guest().write_words(NAME_SIZE, &[room]).unwrap();
        let call = if wide { lookup_privilege_name_w } else { lookup_privilege_name_a };
        let done = call(&mut heap, (NONE, KIND, NAME, NAME_SIZE)).unwrap();
        match privilege::name(low).filter(|_| high == 0) {
            None => prop_assert_eq!((done, word(&mut heap, NAME_SIZE)), (Answer::fail(super::NO_SUCH_PRIVILEGE, 0), room)),
            Some(name) if room <= len(name) => {
                prop_assert_eq!((done, word(&mut heap, NAME_SIZE)), (Answer::fail(WinError::INSUFFICIENT_BUFFER, 0), len(name).saturating_add(1)));
            }
            Some(name) => {
                prop_assert_eq!((done, word(&mut heap, NAME_SIZE)), (Answer::fail(WinError::SUCCESS, 1), len(name)));
                prop_assert_eq!(name_at(chars, &mut heap.guest(), NAME).unwrap(), Some(name.to_owned()));
            }
        }
    }
}
