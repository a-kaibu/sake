use proptest::prelude::*;

use super::{Access, Opening, SecurityRights, Share};

fn opening() -> impl Strategy<Value = Opening> {
    (any::<[bool; 4]>(), any::<[bool; 3]>(), any::<bool>()).prop_map(|([read, write, delete, attributes], [shared_read, shared_write, shared_delete], vanishes)| Opening {
        access: Access { read, write, delete, attributes, security: SecurityRights::older(read || write) },
        share: Share { read: shared_read, write: shared_write, delete: shared_delete },
        vanishes,
    })
}

proptest! {
    /// 衝突は順に依らず、全てを許すものどうしと、中身に触れない開き方では起きない。
    #[test]
    fn sharing_is_symmetric_and_quiet_openings_never_clash(one in opening(), other in opening()) {
        prop_assert_eq!(one.clashes(other), other.clashes(one));
        let open = Opening { share: Share::ALL, ..one }.clashes(Opening { share: Share::ALL, ..other });
        prop_assert!(!open);
        let quiet = Opening { access: Access { read: false, write: false, delete: false, ..one.access }, ..one };
        prop_assert!(!quiet.clashes(other));
        prop_assert!(quiet.reads_host());
        prop_assert_eq!(one.access.security.read_control, one.access.read || one.access.write);
        prop_assert!(!one.access.security.write_dac && !one.access.security.write_owner);
    }
}
