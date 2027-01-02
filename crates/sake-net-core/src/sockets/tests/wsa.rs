//! `WSASocket` の群・旗・WSAPROTOCOL_INFO の答えを、測った規則を書き下した模型と比べる。

use proptest::prelude::*;
use sake_kernel32_core::handles::Handle;
use sake_winapi::args::{AddressFamily, Flags, Number, Protocol, SocketKind};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};

use super::{Count, World};
use crate::address::calls::tests::{memory, process};
use crate::sockets::Winsock;
use crate::sockets::make::{Making, wsa_socket};

/// WSAPROTOCOL_INFO を置く番地。
const INFO: u32 = 0x1000;

proptest! {
    /// 群が 0〜2 で受ける旗なら作り、継がない旗のときだけハンドルを継がない。他は WSAEINVAL でソケットを作らない。
    /// 目録の番号の無い WSAPROTOCOL_INFO は、引数がどれでも WSAEINVAL。
    #[test]
    fn groups_flags_and_protocol_information_are_checked(
        udp in any::<bool>(),
        group in prop_oneof![0..5_u32, any::<u32>()],
        flags in prop_oneof![0..0x200_u32, any::<u32>()],
        told in any::<bool>(),
    ) {
        let mut world = World::default();
        let mut bytes = memory(INFO, 0x100);
        bytes.extend((0x24..0x28).map(|offset| (INFO | offset, 0)));
        let info = Va::new(if told { INFO } else { 0 });
        let answer = {
            let World { table, handles, machine, made } = &mut world;
            let winsock = Winsock { started: 1, table, handles, machine, process: process() };
            let state = Making { winsock, marks: Count(made), guest: Guest::new(&mut bytes, process()) };
            let kind = SocketKind(if udp { 2 } else { 1 });
            wsa_socket(state, (AddressFamily(2), kind, Protocol(0), info, Number(group), Flags(flags))).map_err(|halt| TestCaseError::fail(format!("{halt:?}")))?
        };
        let leaves = if udp { 0x14 } else { 0 };
        if !told && group < 3 && flags & !(0x181 | leaves) == 0 {
            prop_assert_eq!(world.made, 1);
            let inherited = world.handles.inherited(Handle(answer.value));
            prop_assert_eq!(inherited, Some(flags & 0x180 == 0));
        } else {
            prop_assert_eq!(world.made, 0);
            prop_assert_eq!(answer.error, Some(WinError::WSA_INVALID));
        }
    }
}
