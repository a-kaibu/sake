use proptest::prelude::*;

use super::*;

fn subjects() -> impl Strategy<Value = Vec<Subject>> {
    let known = "(Users|Everyone|SYSTEM|Guest|SAKE|Medium Mandatory Level)".prop_map(|name| {
        let account = Account::by_name(&name).unwrap();
        subject_of(&account.sid()).unwrap()
    });
    let unlisted = (2000_u32..).prop_map(|number| {
        let sid: Vec<u8> = super::super::domains::builtin_sid().into_iter().chain(number.to_le_bytes()).collect();
        let mut sid = sid;
        sid[1] = 2;
        subject_of(&sid).unwrap()
    });
    let loose = Just(subject_of(&[1, 1, 0, 0, 0, 0, 0, 9, 7, 0, 0, 0]).unwrap());
    prop::collection::vec(prop_oneof![known, unlisted, loose], 0..8)
}

proptest! {
    #[test]
    fn a_known_sid_names_its_account(name in "(Users|Everyone|SYSTEM|Guest|BUILTIN)") {
        let account = Account::by_name(&name).unwrap();
        let Some(Subject::Known(found, _)) = subject_of(&account.sid()) else { panic!("unknown") };
        prop_assert_eq!(found, account);
    }

    #[test]
    fn account_domains_come_last(subjects in subjects()) {
        let held: Vec<bool> = referenced(&subjects).iter().map(Domain::holds_accounts).collect();
        prop_assert!(held.windows(2).all(|pair| !pair[0] || pair[1]));
    }

    #[test]
    fn every_sid_points_into_the_domain_list(subjects in subjects()) {
        let (domains, named) = translate(&subjects);
        prop_assert_eq!(named.len(), subjects.len());
        for (one, subject) in named.iter().zip(&subjects) {
            match subject {
                Subject::Loose(_) => prop_assert_eq!(one.domain, NONE),
                Subject::Known(..) | Subject::Unlisted(..) => prop_assert!(usize::try_from(one.domain).unwrap() < domains.len()),
            }
        }
    }
}
