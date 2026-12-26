use proptest::prelude::*;

use super::{ACCOUNTS, Account, Kind, MACHINE_NAME, USER_NAME};

#[test]
fn every_sid_finds_its_account() {
    for account in ACCOUNTS {
        assert_eq!(Account::by_sid(&account.sid()), Some(account));
    }
}

#[test]
fn every_qualified_name_finds_its_account() {
    for account in ACCOUNTS.iter().filter(|account| account.kind != Kind::Domain && !account.domain.is_empty()) {
        let qualified = format!("{}\\{}", account.domain, account.name);
        assert_eq!(Account::by_name(&qualified), Some(account), "{qualified}");
    }
}

#[test]
fn the_machine_and_the_user_are_told_apart() {
    assert_eq!(Account::by_name(MACHINE_NAME).map(|account| account.kind), Some(Kind::Domain));
    assert_eq!(Account::by_name(USER_NAME).map(|account| account.kind), Some(Kind::User));
}

#[test]
fn the_machine_qualified_with_itself_is_the_user_of_the_same_name() {
    let qualified = format!("{MACHINE_NAME}\\{MACHINE_NAME}");
    assert_eq!(Account::by_name(&qualified).map(|account| account.kind), Some(Kind::User));
}

/// 番号と種類の組 (winnt.h の SID_NAME_USE の番号)。
const USES: [(u32, Kind); 6] = [(1, Kind::User), (2, Kind::Group), (3, Kind::Domain), (4, Kind::Alias), (5, Kind::WellKnownGroup), (10, Kind::Label)];

proptest! {
    /// 種類の番号は SID_NAME_USE の番号で、違う種類は違う番号になる。
    #[test]
    fn codes_are_the_numbers_of_the_kinds(use_ in prop::sample::select(USES.to_vec()), other in prop::sample::select(USES.to_vec())) {
        prop_assert_eq!(use_.1.code(), use_.0);
        prop_assert_eq!(use_.1.code() == other.1.code(), use_.1 == other.1);
    }

    #[test]
    fn a_found_name_is_an_account_of_its_sid(name in "\\PC{0,40}") {
        if let Some(account) = Account::by_name(&name) {
            prop_assert_eq!(Account::by_sid(&account.sid()), Some(account));
        }
    }

    #[test]
    fn any_bytes_are_looked_up(sid in proptest::collection::vec(any::<u8>(), 0..72)) {
        if let Some(account) = Account::by_sid(&sid) {
            prop_assert_eq!(account.sid().len(), sid.len());
        }
    }
}

proptest::proptest! {
    #[test]
    fn the_wide_user_name_is_cut_to_the_room(room in 0u32..12) {
        let whole: Vec<u8> = super::USER_NAME.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
        let written = super::user_name_wide(room);
        proptest::prop_assert_eq!(written.len(), whole.len().min(usize::try_from(room).unwrap().saturating_mul(2)));
        proptest::prop_assert!(whole.starts_with(&written));
    }

    #[test]
    fn every_account_kind_has_its_own_code(kind in proptest::sample::select(vec![super::Kind::User, super::Kind::Group, super::Kind::Domain, super::Kind::Alias, super::Kind::WellKnownGroup, super::Kind::Label])) {
        proptest::prop_assert!([1, 2, 3, 4, 5, 10].contains(&kind.code()));
    }
}
