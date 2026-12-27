use proptest::prelude::*;

use super::*;

fn sids() -> impl Strategy<Value = Vec<u8>> {
    (0_u8..20, prop::collection::vec(any::<u32>(), 0..6)).prop_map(|(authority, parts)| {
        let count = u8::try_from(parts.len()).unwrap();
        [1, count, 0, 0, 0, 0, 0, authority].into_iter().chain(parts.iter().flat_map(|part| part.to_le_bytes())).collect()
    })
}

proptest! {
    #[test]
    fn an_account_lies_one_step_below_its_domain(sid in sids(), name in "(Everyone|SYSTEM|Users|Guest|SAKE|BUILTIN|Medium Mandatory Level)") {
        if let Some(above) = parent(&sid) {
            let length = sid.len().wrapping_sub(4);
            prop_assert_eq!(above.len(), length);
            prop_assert_eq!(above[1], sid[1].wrapping_sub(1));
            prop_assert_eq!((above[0], &above[2..]), (sid[0], &sid[2..length]));
        } else {
            prop_assert_eq!(sid[1], 0);
        }
        let account = Account::by_name(&name).unwrap();
        let domain = domain_of(account).unwrap();
        if account.kind == Kind::Domain {
            prop_assert_eq!(&domain.sid, &account.sid());
            prop_assert!(domain.holds_accounts());
        } else {
            prop_assert_eq!(Some(domain.sid), parent(&account.sid()));
        }
    }

    #[test]
    fn a_machine_account_lies_in_the_machine_domain(rid in any::<u32>()) {
        let mut account = machine_sid();
        account[1] = account[1].wrapping_add(1);
        account.extend_from_slice(&rid.to_le_bytes());
        prop_assert_eq!(parent(&account), Some(machine_sid()));
    }

    #[test]
    fn a_domain_is_listed_once(picks in prop::collection::vec(sids(), 0..8)) {
        let mut domains = Vec::new();
        for sid in picks {
            let at = index_of(&mut domains, Domain { name: String::new(), sid: sid.clone() });
            prop_assert_eq!(&domains[usize::try_from(at).unwrap()].sid, &sid);
        }
        for (at, one) in domains.iter().enumerate() {
            prop_assert!(domains.iter().skip(at.wrapping_add(1)).all(|other| other.sid != one.sid));
        }
    }
}
