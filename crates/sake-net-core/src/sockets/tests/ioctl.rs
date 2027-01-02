//! `WSAIoctl` がメモリに書くのは、書いたバイト数の置き場と、成功したときに数えた分の出力だけ。

use proptest::prelude::*;
use sake_winapi::args::{AddressFamily, Capacity, DataLength, IoctlCode, Protocol, SocketHandle, SocketKind};
use sake_winapi::guest::{Guest, Ptr, Va};
use sake_winapi::word::Word;

use super::{Count, World};
use crate::address::calls::tests::{memory, process};
use crate::sockets::Winsock;
use crate::sockets::ioctl::wsa_ioctl;
use crate::sockets::make::{Making, socket};
use crate::sockets::options::Options;

const INPUT: u32 = 0x1000;
const OUTPUT: u32 = 0x2000;
const RETURNED: u32 = 0x3000;
/// 書く前のバイト。
const FILL: u8 = 0xCC;

proptest! {
    /// 知っている命令を、任意の長さの入れ物で作り立てのソケットに出す。
    #[test]
    fn only_the_counted_bytes_are_written(
        code in prop::sample::select(vec![
            0x8004_667E_u32, 0x4004_667F, 0x4004_7307, 0x9800_0004, 0x9800_000C, 0x9800_000F, 0x4800_0022, 0x4004_747B,
            0x9800_0010, 0x9800_0017, 0x2800_0002, 0xC800_0006,
        ]),
        udp in any::<bool>(),
        input_len in 0..32_u32,
        output_len in 0..32_u32,
    ) {
        let mut world = World::default();
        let mut bytes = memory(INPUT, 0x20);
        bytes.extend(memory(OUTPUT, 0x20));
        bytes.extend(memory(RETURNED, 4));
        let before = bytes.clone();
        let World { table, handles, machine, made } = &mut world;
        let mut nothing = memory(0, 0);
        let winsock = Winsock { started: 1, table, handles, machine, process: process() };
        let state = Making { winsock, marks: Count(made), guest: Guest::new(&mut nothing, process()) };
        let kind = SocketKind(if udp { 2 } else { 1 });
        let opened = socket(state, (AddressFamily(2), kind, Protocol(0))).map_err(|halt| TestCaseError::fail(format!("{halt:?}")))?;
        let winsock = Winsock { started: 1, table, handles, machine, process: process() };
        let options = Options { winsock, guest: Guest::new(&mut bytes, process()), now: 0 };
        let arguments = (
            SocketHandle(opened.value), IoctlCode(code), Va::new(INPUT), DataLength(input_len), Va::new(OUTPUT), Capacity(output_len),
            Va::new(RETURNED), Ptr::new(0), Ptr::new(0),
        );
        let answer = wsa_ioctl((options, Word::Narrow), arguments).map_err(|halt| TestCaseError::fail(format!("{halt:?}")))?;
        let told: Vec<u8> = (0..4).filter_map(|at| bytes.get(&(RETURNED | at)).copied()).collect();
        let count = match <[u8; 4]>::try_from(told.as_slice()) {
            Ok([FILL, FILL, FILL, FILL]) | Err(_) => 0,
            Ok(written) => u32::from_le_bytes(written),
        };
        let changed = |from: u32| (from..from | 0x20).filter(|at| bytes.get(at) != before.get(at)).count();
        prop_assert_eq!(changed(INPUT), 0);
        if answer.value == 0 {
            prop_assert!(count <= output_len);
            prop_assert!(changed(OUTPUT) <= usize::try_from(count).map_err(|_| TestCaseError::fail("長さ"))?);
        } else {
            prop_assert_eq!(count, 0);
            prop_assert_eq!(changed(OUTPUT), 0);
        }
    }
}
