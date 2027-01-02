//! `gethostbyname`・`gethostbyaddr`。
//!
//! Windows 実機 (guest/hostent.golden) の規則:
//! - この機械の名前・`localhost`・NULL・空の名前は、この機械の名前。番地は、この機械のただ一つの 127.0.0.1。
//! - 先頭に 0 の無い十進の四つの部品の住所は、書いたままの名前とその番地。数の形の他の書き方と、名前にならない字の並びは
//!   WSAHOST_NOT_FOUND。
//! - よその機械の名前は、呼ぶ側が外との通信を引き受けていれば呼ぶ側に引かせる。いなければ WSAHOST_NOT_FOUND。
//! - `gethostbyaddr` は、AF_INET6 なら 16 バイトの長さだけを受け、他の家族は長さによらず 4 バイトの IPv4 の番地を読む。
//!   127.0.0.1・0.0.0.0・::1・:: はこの機械の名前で、他の番地は WSANO_DATA。

use core::net::{Ipv4Addr, Ipv6Addr};

use sake_winapi::args::Number;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Halt, Operation, Step, refuse_fault};

use super::{DatabaseNext, Databases, Flow, Slot, database, nothing};
use crate::cases::Ws2_32Case;
use crate::netdb::Record;
use crate::sockets::name::{NameAsk, Named};
use crate::winsock::resolve::{INET, INET6, unanswered};

database!(
    /// `gethostbyname(名前)`。
    GetHostByName, (Va,), by_name
);
database!(
    /// `gethostbyaddr(番地, 長さ, 家族)`。
    GetHostByAddr, (Va, Number, Number), by_address
);

/// `gethostbyname` の名前の分け方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Naming {
    /// この機械。
    Own,
    /// 書かれた番地。
    Literal([u8; 4]),
    /// よその機械の名前になりうる。
    Elsewhere,
    /// 誰も答えない字の並び。
    Nobody,
}

/// この機械の名前が `host` のときの、名前 `name` の分け方。
///
/// # 契約
/// - 後: 名前の大文字と小文字は区別しない @test(sake-net-core netdb::calls::tests::names_are_sorted_by_their_shape)
#[must_use]
pub fn naming(name: &[u8], host: &[u8]) -> Naming {
    if name.is_empty() || [host, &b"localhost"[..], b"localhost."].iter().any(|own| name.eq_ignore_ascii_case(own)) {
        return Naming::Own;
    }
    if let Some(address) = core::str::from_utf8(name).ok().and_then(|text| text.parse::<Ipv4Addr>().ok()) {
        return Naming::Literal(address.octets());
    }
    let spelled = match name.split_last() {
        Some((b'.', spelled)) => spelled,
        Some(_) | None => name,
    };
    if unanswered(name) || spelled.len() > 255 || !labelled(spelled) {
        return Naming::Nobody;
    }
    Naming::Elsewhere
}

/// 点で区切った部分がどれも、空でない英数字と `-` と `_` か。
fn labelled(name: &[u8]) -> bool {
    let mut length = 0usize;
    for unit in name {
        match unit {
            b'.' if length == 0 => return false,
            b'.' => length = 0,
            b'-' | b'_' => length = length.saturating_add(1),
            _ if unit.is_ascii_alphanumeric() => length = length.saturating_add(1),
            _ => return false,
        }
    }
    length != 0
}

/// この機械の番地 `address` の HOSTENT。
fn held(name: &[u8], family: u32, address: Vec<u8>) -> Record {
    let [low, high, ..] = family.to_le_bytes();
    Record::Host { name: name.to_vec(), aliases: Vec::new(), family: u16::from_le_bytes([low, high]), addresses: vec![address] }
}

fn by_name(state: &mut Databases<'_>, (name,): (Va,)) -> Result<Flow, Halt> {
    let name = if name.get() == 0 { Some(Vec::new()) } else { state.name(name)? };
    let Some(name) = name else { return Ok(nothing(WinError::WSA_HOST_NOT_FOUND)) };
    match naming(&name, state.host) {
        Naming::Own => {
            let record = held(state.host, INET, Ipv4Addr::LOCALHOST.octets().to_vec());
            state.answer(record, Slot::Host)
        }
        Naming::Literal(address) => state.answer(held(&name, INET, address.to_vec()), Slot::Host),
        Naming::Elsewhere if state.machine.networked() => {
            let lookup = state.machine.look_up(name.clone());
            state.looking.insert(state.thread, lookup);
            Ok(Step::Ask(NameAsk::Wait, DatabaseNext::Looking { name }))
        }
        Naming::Elsewhere | Naming::Nobody => Ok(nothing(WinError::WSA_HOST_NOT_FOUND)),
    }
}

impl Databases<'_> {
    /// 起こされた後。名前の答えがまだなら待ち直す。
    pub(super) fn woken(&mut self, name: Vec<u8>) -> Result<Flow, Halt> {
        let lookup = *self.looking.get(&self.thread).ok_or(Halt::Broken(sake_core::end::Broken::State("名前を引く呼び出しの覚えが無い")))?;
        let Some(found) = self.machine.answer_of(lookup) else { return Ok(Step::Ask(NameAsk::Wait, DatabaseNext::Looking { name })) };
        self.looking.remove(&self.thread);
        if found.four.is_empty() {
            return Ok(nothing(if found.six { WinError::WSA_NO_DATA } else { WinError::WSA_HOST_NOT_FOUND }));
        }
        let canonical = match found.canonical {
            Some(mut canonical) => {
                if canonical.last() == Some(&b'.') {
                    canonical.pop();
                }
                canonical
            }
            None => name.clone(),
        };
        // 正式な名前が問うた名前と違えば、問うた名前は別名 (実機の www.github.com)。
        let aliases = if canonical.eq_ignore_ascii_case(&name) { Vec::new() } else { vec![name] };
        let [low, high, ..] = INET.to_le_bytes();
        let mut addresses: Vec<Vec<u8>> = Vec::new();
        for address in found.four {
            if !addresses.iter().any(|one| *one == address) {
                addresses.push(address.to_vec());
            }
        }
        self.answer(Record::Host { name: canonical, aliases, family: u16::from_le_bytes([low, high]), addresses }, Slot::Host)
    }
}

fn by_address(state: &mut Databases<'_>, (at, length, family): (Va, Number, Number)) -> Result<Flow, Halt> {
    let six = family.0 == INET6;
    if at.get() == 0 || (six && length.0 != 16) {
        return Ok(nothing(WinError::WSA_INVALID));
    }
    let (family, address, own, loopback) = if six {
        let bytes = refuse_fault(state.guest.read::<16>(at), Ws2_32Case::ResolveBadPointer)?;
        let address = Ipv6Addr::from(bytes);
        (INET6, bytes.to_vec(), address.is_loopback() || address.is_unspecified(), address.is_loopback())
    } else {
        let bytes = refuse_fault(state.guest.read::<4>(at), Ws2_32Case::ResolveBadPointer)?;
        let address = Ipv4Addr::from(bytes);
        (INET, bytes.to_vec(), address == Ipv4Addr::LOCALHOST || address.is_unspecified(), address.is_loopback())
    };
    if own {
        let record = held(state.host, family, address);
        return state.answer(record, Slot::Host);
    }
    if !loopback && state.machine.networked() {
        return Err(Halt::Refused(Ws2_32Case::ReverseLookup.into()));
    }
    Ok(nothing(WinError::WSA_NO_DATA))
}
