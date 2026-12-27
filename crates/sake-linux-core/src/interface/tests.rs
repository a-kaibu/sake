use proptest::prelude::*;

use super::*;
use crate::netlink::interfaces;

fn layout() -> impl Strategy<Value = Layout> {
    prop_oneof![Just(Layout::Narrow), Just(Layout::Wide)]
}

proptest! {
    #[test]
    fn only_known_commands_are_taken(number: u32) {
        prop_assert!(command(number).is_none() || (0x890B..=0x8970).contains(&number));
    }

    #[test]
    fn answers_keep_the_rest(number in 0x890Bu32..=0x8970, request in prop::collection::vec(any::<u8>(), 40), named in prop_oneof![Just(&b"lo\0"[..]), Just(&b"eth0\0"[..]), Just(&b"lo:1\0"[..]), Just(&b"no\0"[..])], address: [u8; 4], layout in layout()) {
        let Some(command) = command(number) else { return Ok(()) };
        let mut request = request[..layout.length()].to_vec();
        overwrite(&mut request, 0, named);
        let listed = interfaces(Some(address));
        if let Ok(written) = answer(command, &request, &listed, layout) {
            prop_assert_eq!(written.len(), request.len());
            if command == Command::Device(Field::Name) {
                prop_assert_eq!(&written[NAME..], &request[NAME..]);
            } else {
                prop_assert_eq!(written[NAME - 1], 0);
                prop_assert_eq!(&written[..NAME - 1], &request[..NAME - 1]);
            }
        }
    }

    #[test]
    fn the_room_reads_back(length: i32, at: u32, layout in layout()) {
        let gap = if layout == Layout::Wide { 4 } else { 0 };
        let width = if layout == Layout::Wide { 8 } else { 4 };
        let asked = [&length.to_le_bytes()[..], &vec![0xAA; gap], &u64::from(at).to_le_bytes()[..width]].concat();
        prop_assert_eq!(asked.len(), layout.list_length());
        prop_assert_eq!(room(&asked, layout), Room { length, at: at.into() });
    }

    #[test]
    fn the_list_fits_the_room(room in proptest::option::of(-100i32..200), address: [u8; 4], layout in layout()) {
        let (written, length) = list(&interfaces(Some(address)), room, layout);
        match room {
            None => prop_assert_eq!(length, layout.length().saturating_mul(2)),
            Some(room) => {
                prop_assert_eq!(length, written.len());
                prop_assert_eq!(length.checked_rem(layout.length()), Some(0));
                prop_assert!(length <= usize::try_from(room).unwrap_or(0));
            }
        }
    }
}
