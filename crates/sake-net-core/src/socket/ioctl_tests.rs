//! `WSAIoctl` の行いが、入れ物の足りるときだけ選ばれること。

use proptest::prelude::*;

use super::ioctl::{Action, Buffers, HANDLES, Role, decide};

proptest! {
    /// 入力を読む行いは読む長さが、出力を書く行いは書く長さがある。
    #[test]
    fn actions_fit_their_buffers(
        code in prop_oneof![any::<u32>(), prop::sample::select(vec![
            0x8004_667E_u32, 0x4004_667F, 0x4004_7307, 0x9800_0004, 0x9800_000C, 0x9800_000F, HANDLES[0], 0x4004_747B,
            0x9800_0010, 0x9800_0017, 0x2800_0002, 0xC800_0006, 0xC800_0014,
        ])],
        role in prop::sample::select(vec![Role::Unconnected, Role::Connected, Role::Datagram]),
        input in 0..40_u32,
        output in 0..40_u32,
        pointer in prop::sample::select(vec![4_u32, 8]),
    ) {
        if let Some(Ok(action)) = decide(code, role, Buffers { input, output, pointer }) {
            let (reads, writes) = match action {
                Action::Nonblocking => (4, 0),
                Action::ConnectionReset => (1, 0),
                Action::Available | Action::AtMark | Action::Backlog => (0, 4),
                Action::Handle => (0, pointer),
                Action::Route => (16, 0),
                Action::Extension => (16, pointer),
                Action::Accept | Action::Keep => (0, 0),
            };
            prop_assert!(input >= reads && output >= writes);
        }
    }
}
