use proptest::prelude::*;

use super::*;
use crate::account::Account;

proptest! {
    #[test]
    fn only_measured_accounts_answer(name in "(Users|Administrators|Everyone|SERVICE|SYSTEM|Guest|NETWORK)") {
        let rights = rights_of(&Account::by_name(&name).unwrap().sid());
        match name.as_str() {
            "Guest" | "NETWORK" => prop_assert!(rights.is_none()),
            "SYSTEM" => prop_assert!(rights.unwrap().is_empty()),
            _ => prop_assert!(rights.unwrap().iter().all(|right| right.starts_with("Se"))),
        }
    }
}
