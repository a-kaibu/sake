//! CreateNamedPipe の引数と、端の権利の性質。Windows 実機との照合は guest/npname.c・guest/npstate.c の縦断試験。

use super::{asked, opened, refused, served};
use crate::win::error::WinError;
use crate::win::kernel32::pipe::Rights;

/// 通る引数は、向きがあり、知っているビットだけで、メッセージの読み方がメッセージのパイプにあり、数が 1 から 255 のもの。
#[kani::proof]
#[kani::unwind(1)]
fn named_pipe_arguments() {
    let (open, mode, most): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    let known = open & !0xC10C_0003 == 0 && mode < 16;
    let right = known && open & 3 != 0 && mode & 6 != 2 && (1..=255).contains(&most);
    let expected = if !right {
        Some(87)
    } else if open & 0x0100_0000 != 0 {
        Some(1314)
    } else {
        None
    };
    assert_eq!(refused(open, mode, most).map(WinError::number), expected);
}

/// サーバーの端は流れる向きの権利だけ、クライアントの端は求めた権利と READ_ATTRIBUTES を持つ。
#[kani::proof]
#[kani::unwind(1)]
fn named_pipe_rights() {
    let (inward, outward): (bool, bool) = (kani::any(), kani::any());
    let server = served(inward, outward);
    assert_eq!((server.has(Rights::READ), server.has(Rights::WRITE)), (inward, outward));
    assert_eq!((server.has(Rights::READ_ATTRIBUTES), server.has(Rights::WRITE_ATTRIBUTES)), (inward, outward));
    let access: u32 = kani::any();
    if let Some(rights) = asked(access) {
        let all = access & 0x1200_0000 != 0;
        assert!(rights.has(Rights::READ_ATTRIBUTES));
        assert_eq!(rights.has(Rights::READ), all || access & 0x8000_0001 != 0);
        assert_eq!(rights.has(Rights::WRITE), all || access & 0x4000_0002 != 0);
        assert_eq!(rights.has(Rights::WRITE_ATTRIBUTES), all || access & 0x4000_0100 != 0);
    }
    let how: u32 = kani::any();
    assert_eq!(opened(how).map(WinError::number), match how { 1..=3 => Some(0), 4 => Some(183), _ => None });
}
