//! `WSAIoctl`。命令ごとの答えは [`crate::socket::ioctl`]。重ねた入出力、完了の関数、拡張の関数の番地、機械の外の宛先は
//! 扱わない。

use sake_kernel32_core::handles::SocketKey;
use sake_winapi::args::{Capacity, DataLength, IoctlCode, SocketHandle};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Ptr, Va};
use sake_winapi::step::{Answer, Halt, refuse_fault};
use sake_winapi::word::Word;

use super::options::{Options, available, put, set_blocking, word};
use super::{done, error_of, failed};
use crate::cases::Ws2_32Case;
use crate::inet::{Endpoint, Transport};
use crate::socket::Refusal;
use crate::socket::ioctl::{Action, Buffers, Fault, IDEAL_BACKLOG, Role, decide};
use crate::winsock::datagram::Unreachables;

/// `WSAIoctl` の知っている拡張の関数の GUID (AcceptEx・ConnectEx・DisconnectEx・GetAcceptExSockaddrs・TransmitFile・WSARecvMsg・
/// WSASendMsg)。
const EXTENSIONS: [[u8; 16]; 7] = [
    [0xf1, 0x7d, 0x36, 0xb5, 0xac, 0xcb, 0xcf, 0x11, 0x95, 0xca, 0x00, 0x80, 0x5f, 0x48, 0xa1, 0x92],
    [0xb9, 0x07, 0xa2, 0x25, 0xf3, 0xdd, 0x60, 0x46, 0x8e, 0xe9, 0x76, 0xe5, 0x8c, 0x74, 0x06, 0x3e],
    [0x11, 0x2e, 0xda, 0x7f, 0x30, 0x86, 0x6f, 0x43, 0xa0, 0x31, 0xf5, 0x36, 0xa6, 0xee, 0xc1, 0x57],
    [0xf2, 0x7d, 0x36, 0xb5, 0xac, 0xcb, 0xcf, 0x11, 0x95, 0xca, 0x00, 0x80, 0x5f, 0x48, 0xa1, 0x92],
    [0xf0, 0x7d, 0x36, 0xb5, 0xac, 0xcb, 0xcf, 0x11, 0x95, 0xca, 0x00, 0x80, 0x5f, 0x48, 0xa1, 0x92],
    [0xc8, 0xd7, 0x89, 0xf6, 0x1f, 0x6f, 0x6b, 0x43, 0x8a, 0x53, 0xe5, 0x4f, 0xe3, 0x51, 0xc3, 0x22],
    [0x12, 0xe7, 0x41, 0xa4, 0x4f, 0x75, 0xca, 0x43, 0x84, 0xa7, 0x0d, 0xee, 0x44, 0xcf, 0x60, 0x6d],
];

/// 入力の入れ物。
#[derive(Clone, Copy, Debug)]
struct Input {
    at: Va,
    len: u32,
}

/// 出力の入れ物と、書いたバイト数の置き場。
#[derive(Clone, Copy, Debug)]
struct Output {
    at: Va,
    len: u32,
    returned: Va,
}

/// 引数の組。
pub type Arguments = (SocketHandle, IoctlCode, Va, DataLength, Va, Capacity, Va, Ptr, Ptr);

/// `WSAIoctl(ソケット, 命令, 入力, 長さ, 出力, 長さ, 書いたバイト数, 重ねた入出力, 完了の関数)`。
///
/// # Errors
///
/// 測っていない命令と引数は扱わない。
pub fn wsa_ioctl((mut state, width): (Options<'_>, Word), (socket, code, input, input_len, output, output_len, returned, overlapped, routine): Arguments) -> Result<Answer, Halt> {
    let key = match state.winsock.find(socket.0)? {
        Ok(key) => key,
        Err(error) => return Ok(failed(error)),
    };
    if returned.get() == 0 {
        return Ok(failed(WinError::WSA_FAULT));
    }
    let unmeasured = || Halt::Refused(Ws2_32Case::UnmeasuredSocketCommand.into());
    if overlapped != Ptr::new(0) || routine != Ptr::new(0) {
        return Err(unmeasured());
    }
    let input = Input { at: input, len: if input.get() == 0 { 0 } else { input_len.0 } };
    let output = Output { at: output, len: if output.get() == 0 { 0 } else { output_len.0 }, returned };
    let role = role(&mut state, key)?;
    let buffers = Buffers { input: input.len, output: output.len, pointer: width.size() };
    match decide(code.0, role, buffers).ok_or_else(unmeasured)? {
        Ok(action) => act(&mut state, (socket, key), action, (input, output, width)),
        Err(refused) => {
            if let Some(told) = refused.returned {
                put(&mut state.guest, output.returned, &told.to_le_bytes())?;
            }
            Ok(failed(match refused.fault {
                Fault::Buffer => WinError::WSA_FAULT,
                Fault::Invalid => WinError::WSA_INVALID,
                Fault::NotSupported => WinError::WSA_OPERATION_NOT_SUPPORTED,
                Fault::NotConnected => WinError::WSA_NOT_CONNECTED,
            }))
        }
    }
}

/// 命令の分けるソケットの種類。
fn role(state: &mut Options<'_>, key: SocketKey) -> Result<Role, Halt> {
    let (transport, _) = state.winsock.traits(key)?;
    Ok(match transport {
        Transport::Datagram => Role::Datagram,
        Transport::Stream if state.winsock.machine.remote(state.winsock.owner(key)).is_some() => Role::Connected,
        Transport::Stream => Role::Unconnected,
    })
}

/// 行いをして、書いたバイト数を書く。
fn act(state: &mut Options<'_>, (socket, key): (SocketHandle, SocketKey), action: Action, (input, output, width): (Input, Output, Word)) -> Result<Answer, Halt> {
    let written = match action {
        Action::Nonblocking => {
            let on = word(&mut state.guest, input.at)?;
            if let Err(error) = set_blocking(state, key, on)? {
                return Ok(failed(error));
            }
            Some(0)
        }
        Action::Available => {
            let available = available(state, key)?;
            put(&mut state.guest, output.at, &available.to_le_bytes())?;
            Some(4)
        }
        Action::AtMark => {
            put(&mut state.guest, output.at, &1_u32.to_le_bytes())?;
            Some(4)
        }
        Action::Accept => Some(0),
        Action::Keep => None,
        Action::ConnectionReset => {
            let told = connection_reset(state, input)?;
            let owner = state.winsock.owner(key);
            state.winsock.machine.datagram_unreachables(owner, told);
            None
        }
        Action::Handle => {
            put(&mut state.guest, output.at, &width.address(socket.0))?;
            Some(width.size())
        }
        Action::Backlog => {
            put(&mut state.guest, output.at, &IDEAL_BACKLOG.to_le_bytes())?;
            Some(4)
        }
        Action::Route => return route(state, input, output),
        Action::Extension => return extension(state, input),
    };
    if let Some(written) = written {
        put(&mut state.guest, output.returned, &written.to_le_bytes())?;
    }
    Ok(done())
}

fn unmeasured_command() -> Halt {
    Halt::Refused(Ws2_32Case::UnmeasuredSocketCommand.into())
}

/// `SIO_UDP_CONNRESET` の入力の BOOL。4 バイトに足りなければある分で読む。
fn connection_reset(state: &mut Options<'_>, input: Input) -> Result<Unreachables, Halt> {
    let length = usize::from(u8::try_from(input.len.min(4)).map_err(|_| unmeasured_command())?);
    let bytes = refuse_fault(state.guest.read_vec(input.at, length), Ws2_32Case::SocketBadPointer)?;
    Ok(if bytes.iter().all(|&byte| byte == 0) { Unreachables::Ignored } else { Unreachables::Told })
}

/// `SIO_ROUTING_INTERFACE_QUERY`。自分の機械の中の IPv4 の宛先へは 127.0.0.1 から送る。
fn route(state: &mut Options<'_>, input: Input, output: Output) -> Result<Answer, Halt> {
    let sockaddr = refuse_fault(state.guest.read::<16>(input.at), Ws2_32Case::SocketBadPointer)?;
    let [family, family_high, _, _, first, second, third, fourth, ..] = sockaddr;
    match u16::from_le_bytes([family, family_high]) {
        2 => {}
        23 => return Err(unmeasured_command()),
        _ => return Ok(failed(error_of(Refusal::FamilyNotSupported))),
    }
    match [first, second, third, fourth] {
        [0, 0, 0, 0] => return Ok(failed(WinError::WSA_INVALID)),
        [127, ..] => {}
        _ => return Err(unmeasured_command()),
    }
    let source = Endpoint { address: [127, 0, 0, 1], port: 0 };
    let [a, b, c, d] = source.address;
    let name = [2, 0, 0, 0, a, b, c, d, 0, 0, 0, 0, 0, 0, 0, 0];
    let needed = 16_u32;
    put(&mut state.guest, output.returned, &needed.to_le_bytes())?;
    if output.len < needed {
        return Ok(failed(WinError::WSA_FAULT));
    }
    put(&mut state.guest, output.at, &name)?;
    Ok(done())
}

/// `SIO_GET_EXTENSION_FUNCTION_POINTER`。知らない GUID は WSAEINVAL。
fn extension(state: &mut Options<'_>, input: Input) -> Result<Answer, Halt> {
    let guid = refuse_fault(state.guest.read::<16>(input.at), Ws2_32Case::SocketBadPointer)?;
    if EXTENSIONS.contains(&guid) {
        return Err(Halt::Refused(Ws2_32Case::ExtensionFunction.into()));
    }
    Ok(failed(WinError::WSA_INVALID))
}
