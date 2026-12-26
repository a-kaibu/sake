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

proptest! {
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
