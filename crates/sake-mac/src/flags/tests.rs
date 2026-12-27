//! 旗を開き方から組み立てて読み、元の開き方になることを確かめる。

use proptest::prelude::*;
use sake_files::{Access, Create, LastLink, Opened, Status};

use super::{Refused, opening, set, shown, status};

/// 状態の旗のビット (xnu の bsd/sys/fcntl.h)。
const BITS: [(u32, Status); 5] = [(0x0004, Status::NONBLOCK), (0x0008, Status::APPEND), (0x0040, Status::ASYNC), (0x0080, Status::SYNC), (0x0040_0000, Status::DATA_SYNC)];

/// 意味を知る全てのビット。
const KNOWN: u32 = 0x0170_0FCF;

/// 開く頼みの元の値。
#[derive(Clone, Copy, Debug)]
struct Asked {
    access: Access,
    chosen: [bool; 5],
    no_follow: bool,
    link_itself: bool,
    create: bool,
    exclusive: bool,
    truncate: bool,
    directory: bool,
    close_on_exec: bool,
}

impl Asked {
    fn status(&self) -> u32 {
        BITS.iter().zip(self.chosen).filter(|(_, chosen)| *chosen).fold(0, |all, ((bit, _), _)| all | bit)
    }

    fn flags(&self) -> u32 {
        let access = match self.access {
            Access::Read | Access::Path => 0,
            Access::Write => 1,
            Access::ReadWrite => 2,
        };
        let others = [(self.no_follow, 0x100), (self.create, 0x200), (self.truncate, 0x400), (self.exclusive, 0x800), (self.directory, 0x10_0000), (self.link_itself, 0x20_0000), (self.close_on_exec, 0x100_0000)];
        others.iter().filter(|(chosen, _)| *chosen).fold(access | self.status(), |all, (_, bit)| all | bit)
    }
}

fn asked() -> impl Strategy<Value = Asked> {
    let access = prop_oneof![Just(Access::Read), Just(Access::Write), Just(Access::ReadWrite)];
    (access, any::<[bool; 5]>(), any::<[bool; 7]>()).prop_map(|(access, chosen, [no_follow, link_itself, create, exclusive, truncate, directory, close_on_exec])| Asked { access, chosen, no_follow, link_itself, create, exclusive, truncate, directory, close_on_exec })
}

/// 状態の旗の立っているものが `chosen` と同じか。
fn holds(status: Status, chosen: [bool; 5]) -> bool {
    BITS.iter().zip(chosen).all(|((_, one), chosen)| status.has(*one) == chosen)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn flags_read_back_as_built(asked in asked(), mode in any::<u16>()) {
        let open = opening(asked.flags(), mode).unwrap();
        let create = match (asked.create, asked.exclusive) {
            (false, _) => Create::No,
            (true, false) => Create::Missing(mode),
            (true, true) => Create::New(mode),
        };
        let link = if asked.no_follow { LastLink::Refuse } else if asked.link_itself { LastLink::Open } else { LastLink::Follow };
        prop_assert_eq!((open.access, open.create, open.link), (asked.access, create, link));
        prop_assert_eq!((open.truncate, open.directory, open.close_on_exec, open.largest, open.kept), (asked.truncate, asked.directory, asked.close_on_exec, None, 0));
        prop_assert!(holds(open.status, asked.chosen));
    }

    #[test]
    fn unknown_flags_are_refused(asked in asked(), extra in any::<u32>()) {
        let flags = asked.flags() | (extra & !KNOWN);
        prop_assume!(flags != asked.flags());
        prop_assert_eq!(opening(flags, 0).map(|_| ()), Err(Refused::Unmeasured));
        // 向きの誤りは、知らない旗より先
        prop_assert_eq!(opening(flags | 3, 0).map(|_| ()), Err(Refused::Direction));
    }

    #[test]
    fn open_flags_show_what_they_set(asked in asked(), written in any::<bool>()) {
        let opened = Opened { access: asked.access, status: status(asked.flags()), written, kept: 0 };
        let access = asked.flags() & 3;
        prop_assert_eq!(shown(opened), access | asked.status() | if written { 0x1_0000 } else { 0 });
    }

    #[test]
    fn setting_flags_adds_one_first(value in any::<u64>()) {
        let low = u32::try_from(value & 0xFFFF_FFFF).unwrap();
        let expected = status(low.wrapping_add(1));
        prop_assert!(BITS.iter().all(|(_, one)| set(value).has(*one) == expected.has(*one)));
    }
}

/// 知らないビットは、一つだけでも止める。
#[test]
fn each_unknown_bit_is_refused_alone() {
    for bit in 0..32 {
        let flags = 1_u32 << bit;
        assert_eq!(opening(flags, 0).map(|_| ()), if flags & KNOWN == 0 { Err(Refused::Unmeasured) } else { Ok(()) }, "{flags:#x}");
    }
}
