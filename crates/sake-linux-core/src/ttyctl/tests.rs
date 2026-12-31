//! 実機 (Linux 6.18) の疑似端末で測った `ioctl` の答え。

use proptest::prelude::*;
use sake_tty_core::{End, Pseudo, Termios};

use super::{device_number, request, Layout, Request, When};
use crate::errno::Errno;

fn perform(pseudo: &mut Pseudo, end: End, command: u32, argument: u64, given: &[u8]) -> Result<Vec<u8>, Errno> {
    request(command).map_or(Err(Errno::NotTerminal), |asked| asked.perform(end, pseudo, 3, argument, given))
}

#[test]
fn commands_are_decoded_like_linux() {
    assert_eq!(request(0x5401), Some(Request::Settings(Layout::Termios)));
    assert_eq!(request(0x802C_542A), Some(Request::Settings(Layout::Termios2)));
    assert_eq!(request(0x5404), Some(Request::SetSettings(Layout::Termios, When::Flushed)));
    for unknown in [0x5415, 0x541C, 0x5432, 0x8901, 0x4008_6602] {
        assert_eq!(request(unknown), None);
    }
    assert_eq!((Request::SetSettings(Layout::Termio, When::Now).takes(), Request::SetWindow.takes(), Request::Window.takes()), (18, 8, 0));
    assert_eq!((device_number(0), device_number(1), device_number(256)), (0x8800, 0x8801, 0x10_8800));
}

#[test]
fn requests_answer_like_linux() {
    let mut pseudo = Pseudo::default();
    let word = |value: u32| Ok(value.to_le_bytes().to_vec());
    assert_eq!(perform(&mut pseudo, End::Master, 0x8004_5439, 0, &[]), word(1));
    assert_eq!(perform(&mut pseudo, End::Master, 0x4004_5431, 0, &0_u32.to_le_bytes()), Ok(Vec::new()));
    assert_eq!(perform(&mut pseudo, End::Master, 0x8004_5430, 0, &[]), word(3));
    for master_only in [0x8004_5430, 0x8004_5438, 0x8004_5439, 0x540F, 0x4004_5431, 0x4004_5436, 0x5420] {
        assert_eq!(perform(&mut pseudo, End::Slave, master_only, 0, &[0; 4]), Err(Errno::NotTerminal), "{master_only:x}");
    }
    assert_eq!(perform(&mut pseudo, End::Master, 0x540F, 0, &[]), word(0));
    assert_eq!(perform(&mut pseudo, End::Slave, 0x5412, 0, &[]), Err(Errno::NotPermitted));
    assert_eq!(perform(&mut pseudo, End::Slave, 0x5410, 0, &[]), Err(Errno::NotTerminal));
    assert_eq!(perform(&mut pseudo, End::Slave, 0x540B, 3, &[]), Err(Errno::Invalid));
    assert_eq!(perform(&mut pseudo, End::Slave, 0x540A, 9, &[]), Err(Errno::Invalid));
    assert_eq!(perform(&mut pseudo, End::Slave, 0x8004_5432, 0, &[]), word(0x8803));
    assert_eq!(perform(&mut pseudo, End::Slave, 0x5423, 0, &1_u32.to_le_bytes()), Err(Errno::Invalid));
    assert_eq!(perform(&mut pseudo, End::Slave, 0x5419, 0, &[]), word(0));
    perform(&mut pseudo, End::Slave, 0x541A, 0, &1_u32.to_le_bytes()).unwrap();
    assert_eq!(perform(&mut pseudo, End::Master, 0x5419, 0, &[]), word(1));
    assert_eq!(perform(&mut pseudo, End::Slave, 0x5414, 0, &[1, 2]), Err(Errno::BadAddress));
    let extended = perform(&mut pseudo, End::Slave, 0x802C_542A, 0, &[]).unwrap();
    assert_eq!((extended.len(), extended.get(36..40)), (44, Some(&38_400_u32.to_le_bytes()[..])));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 装置の番号は、大きい番号 136 と、端末の番号の小さい番号。
    #[test]
    fn the_device_number_keeps_the_terminal_number(number in 0_u32..1 << 20) {
        let device = device_number(number);
        prop_assert_eq!((device >> 8) & 0xFFF, 136);
        prop_assert_eq!((device & 0xFF) | ((device >> 12) & !0xFF), number);
    }

    /// 三つの形のどれで書いても、同じ形で読むと同じ内容。
    #[test]
    fn settings_read_back_in_every_layout(mut bytes: [u8; 36], layout in prop_oneof![Just(Layout::Termios), Just(Layout::Termios2), Just(Layout::Termio)]) {
        // (速さは表にある B38400)
        bytes[8] = (bytes[8] & !0x0F) | 0x0F;
        bytes[9] &= !0x10;
        let mut pseudo = Pseudo::default();
        let (get, set) = match layout {
            Layout::Termios => (0x5401, 0x5402),
            Layout::Termios2 => (0x802C_542A, 0x402C_542B),
            Layout::Termio => (0x5405, 0x5406),
        };
        let mut given = bytes.to_vec();
        given.resize(layout.size(), 0);
        if layout == Layout::Termio {
            given = perform(&mut pseudo, End::Slave, get, 0, &[]).unwrap();
            for (out, byte) in given.iter_mut().zip(bytes) {
                *out = byte;
            }
            // (速さの欄と、使わない 18 バイト目はそのまま)
            given.splice(4..6, [0xBF, 0]);
            if let Some(last) = given.last_mut() {
                *last = 0;
            }
        }
        perform(&mut pseudo, End::Slave, set, 0, &given).unwrap();
        let read = perform(&mut pseudo, End::Slave, get, 0, &[]).unwrap();
        if layout == Layout::Termios2 {
            prop_assert_eq!(read.get(..36), given.get(..36));
        } else {
            prop_assert_eq!(read, given);
        }
        if layout == Layout::Termios {
            prop_assert_eq!(pseudo.termios(), &Termios::read(&bytes));
        }
    }
}
