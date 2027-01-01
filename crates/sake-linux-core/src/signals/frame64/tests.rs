use proptest::prelude::*;

use super::*;
use crate::userns::{Global, Ids};

proptest! {
    #[test]
    fn a_frame_is_aligned_and_stays_on_its_stack(pointer in 0x1_0000_u64..0x7fff_0000_0000, alternate: bool, start in 0x1_0000_u64..0x7fff_0000_0000, size in prop_oneof![Just(0_u64), 2048_u64..65536], inside: bool) {
        let stack = AltStack { start, flags: 0, size };
        let pointer = if inside && size != 0 { start.wrapping_add(size) } else { pointer };
        let stacking = Stacking { pointer, alternate, stack };
        if let Some(place) = stacking.place() {
            prop_assert_eq!(place.math % 64, 0);
            prop_assert_eq!(place.frame % 16, 8);
            prop_assert!(place.frame.wrapping_add(FRAME) <= place.math);
            let entering = alternate && size != 0 && !stack.holds(pointer.wrapping_sub(REDZONE));
            if entering || stack.holds(pointer) {
                prop_assert!(stack.covers(place.frame));
            }
            if entering {
                prop_assert!(place.math.wrapping_add(MATH) <= start.wrapping_add(size));
            } else {
                prop_assert!(place.math.wrapping_add(MATH) <= pointer.wrapping_sub(REDZONE));
            }
        } else {
            prop_assert!(size != 0);
        }
    }

    #[test]
    fn a_context_reads_back(general: [u64; GENERAL], flags: u64, code: u16, stack_selector: u16, error: u64, trap: u64, address: u64, math: u64, stack: [u8; 24], blocked: u64) {
        let context = Context { general, flags, code, stack_selector, error, trap, address, math };
        let written = UserContext { context, stack, blocked };
        let bytes = written.bytes();
        prop_assert_eq!(bytes.len(), CONTEXT_LEN);
        let back = bytes.first_chunk::<CONTEXT_LEN>().map(UserContext::read);
        prop_assert_eq!(back, Some(written));
    }

    #[test]
    fn the_cause_is_written_as_siginfo(number in 1_u8..=64, process: u32, user: u32, address: u64) {
        let fault = info(number, Cause::Fault { code: 1, address }, Ids::Initial);
        prop_assert_eq!(fault[0], number);
        prop_assert_eq!(&fault[8..12], &1_u32.to_le_bytes());
        prop_assert_eq!(&fault[16..24], &address.to_le_bytes());
        let sent = info(number, Cause::Sent { process, user: Global::new(user) }, Ids::Initial);
        prop_assert_eq!(&sent[16..20], &process.to_le_bytes());
        prop_assert_eq!(&sent[20..24], &user.to_le_bytes());
        let unmapped = info(number, Cause::Sent { process, user: Global::new(user) }, Ids::Mapped(None));
        prop_assert_eq!(&unmapped[20..24], &65534_u32.to_le_bytes());
    }

    #[test]
    fn the_first_pending_exception_names_the_code(pending: u32) {
        let order = [(0x01, 7), (0x04, 3), (0x08, 4), (0x12, 5)];
        let expected = order.iter().find(|(bits, _)| pending & bits != 0).map_or(6, |(_, code)| *code);
        prop_assert_eq!(float_code(pending), expected);
    }
}
