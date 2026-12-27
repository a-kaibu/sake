//! ソケットへの、口の `ioctl` (`SIOCGIF*`・`SIOCSIF*`) の読み書き。値は本物のループバックで測った
//! (`guest/linux/process.c` の場面 `interface_requests`)。

use sake_num::{Absent, OrAbsent as _};

use crate::errno::Errno;
use crate::netlink::{Interface, Link};

/// 口の名前の欄の長さ (`IFNAMSIZ`)。値の欄は名前の後ろにある。
const NAME: usize = 16;
/// `AF_INET`。
const INTERNET: u16 = 2;

/// `struct ifreq` の大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// 32 ビットのプロセス。
    Narrow,
    /// 64 ビットのプロセス。
    Wide,
}

impl Layout {
    /// `struct ifreq` の長さ。
    #[must_use]
    pub const fn length(self) -> usize {
        match self {
            Layout::Narrow => 32,
            Layout::Wide => 40,
        }
    }
}

impl Layout {
    /// `struct ifconf` の長さ: 長さの欄 (4 バイト) と、番地の境に置いた置き場の番地。
    #[must_use]
    pub const fn list_length(self) -> usize {
        match self {
            Layout::Narrow => 8,
            Layout::Wide => 16,
        }
    }
}

/// `struct ifconf` の中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Room {
    /// 置き場の長さ。
    pub length: i32,
    /// 置き場の番地 (0 なら無い)。
    pub at: u64,
}

/// `struct ifconf` の読み出し。
///
/// # 契約
/// - 後: 初めの 4 バイトが長さ、後ろの番地の幅が番地 @test(sake-linux-core interface::tests::the_room_reads_back)
#[must_use]
pub fn room(asked: &[u8], layout: Layout) -> Room {
    let length = asked.first_chunk::<4>().map(|bytes| i32::from_le_bytes(*bytes)).absent(Absent::PastEnd, 0);
    let at = match layout {
        Layout::Narrow => asked.get(4..).and_then(|rest| rest.first_chunk::<4>()).map(|bytes| u64::from(u32::from_le_bytes(*bytes))),
        Layout::Wide => asked.get(8..).and_then(|rest| rest.first_chunk::<8>()).map(|bytes| u64::from_le_bytes(*bytes)),
    };
    Room { length, at: at.absent(Absent::PastEnd, 0) }
}

/// 口の値の問い合わせ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    /// 番号から名前。
    Name,
    /// `IFF_*` の下の 16 ビット。
    Flags,
    /// 番地 (宛先の番地も、点と点の口では同じ)。
    Address,
    /// 一斉送信の番地。
    Broadcast,
    /// 網の覆い。
    Netmask,
    /// 経路の重み。
    Metric,
    /// MTU。
    Mtu,
    /// 番地の層の種類と番地。
    Hardware,
    /// 番号。
    Index,
    /// 送る列の長さ。
    QueueLength,
    /// 装置の資源の並び。
    Map,
}

/// 口の `ioctl`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// どのソケットでも尋ねられる値。
    Device(Field),
    /// IPv4 のソケットだけが知る番地の値。
    Internet(Field),
    /// 口の並び (`SIOCGIFCONF`)。
    List,
    /// どのソケットからも変えられる値。
    SetDevice,
    /// IPv4 のソケットだけが知る、番地と経路と ARP の表を変える命令。
    SetInternet,
}

/// `number` の指す口の `ioctl`。
///
/// # 契約
/// - 後: 知らない番号は `None` @test(sake-linux-core interface::tests::only_known_commands_are_taken)
#[must_use]
pub const fn command(number: u32) -> Option<Command> {
    Some(match number {
        0x8910 => Command::Device(Field::Name),
        0x8912 => Command::List,
        0x8913 => Command::Device(Field::Flags),
        0x8915 | 0x8917 => Command::Internet(Field::Address),
        0x8919 => Command::Internet(Field::Broadcast),
        0x891B => Command::Internet(Field::Netmask),
        0x891D => Command::Device(Field::Metric),
        0x8921 => Command::Device(Field::Mtu),
        0x8927 => Command::Device(Field::Hardware),
        0x8933 => Command::Device(Field::Index),
        0x8942 => Command::Device(Field::QueueLength),
        0x8970 => Command::Device(Field::Map),
        0x8914 | 0x891E | 0x8922..=0x8924 | 0x8943 => Command::SetDevice,
        0x890B | 0x890C | 0x8916 | 0x8918 | 0x891A | 0x891C | 0x8953 | 0x8955 => Command::SetInternet,
        _ => return None,
    })
}

/// 名前の欄の、終わりの 0 までの名前。欄の最後の 1 バイトは使わない。
fn name_of(request: &[u8]) -> &[u8] {
    let field = request.get(..NAME - 1).absent_default(Absent::PastEnd);
    field.split(|byte| *byte == 0).next().absent_default(Absent::Empty)
}

/// IPv4 の番地の `sockaddr_in`。
const fn socket_address(address: [u8; 4]) -> [u8; 16] {
    let [family_low, family_high] = INTERNET.to_le_bytes();
    let [a, b, c, d] = address;
    [family_low, family_high, 0, 0, a, b, c, d, 0, 0, 0, 0, 0, 0, 0, 0]
}

/// 欄 `field` の値のバイト。
fn value(interface: &Interface, field: Field, layout: Layout) -> Vec<u8> {
    match field {
        Field::Name => [interface.name.as_bytes(), &[0]].concat(),
        // (`IFF_UP | IFF_LOOPBACK | IFF_RUNNING`、外への口は `IFF_UP | IFF_POINTOPOINT | IFF_RUNNING | IFF_NOARP`)
        Field::Flags => match interface.link {
            Link::Loopback => 0x49u16,
            Link::Point => 0xD1,
        }
        .to_le_bytes()
        .to_vec(),
        Field::Address => socket_address(interface.address).to_vec(),
        Field::Broadcast => socket_address([0; 4]).to_vec(),
        Field::Netmask => socket_address(u32::MAX.checked_shl(32u32.saturating_sub(interface.prefix.into())).absent(Absent::PastEnd, 0).to_be_bytes()).to_vec(),
        Field::Metric => 0u32.to_le_bytes().to_vec(),
        Field::Mtu => match interface.link {
            Link::Loopback => 65_536u32,
            Link::Point => 1_500,
        }
        .to_le_bytes()
        .to_vec(),
        // (`ARPHRD_LOOPBACK` は 6 バイトの 0 の番地を持つ。`ARPHRD_NONE` は番地が無く、欄の全部が 0)
        Field::Hardware => match interface.link {
            Link::Loopback => [&772u16.to_le_bytes()[..], &[0; 6]].concat(),
            Link::Point => [&0xFFFEu16.to_le_bytes()[..], &[0; 14]].concat(),
        },
        Field::Index => interface.index.to_le_bytes().to_vec(),
        Field::QueueLength => 1_000u32.to_le_bytes().to_vec(),
        // (`struct ifmap` の欄: 32 ビットは 4+4+2+1+1+1、64 ビットは 8+8+2+1+1+1 バイト)
        Field::Map => match layout {
            Layout::Narrow => vec![0; 13],
            Layout::Wide => vec![0; 21],
        },
    }
}

/// `bytes` の `at` からを `with` にする。
fn overwrite(bytes: &mut [u8], at: usize, with: &[u8]) {
    for (to, from) in bytes.iter_mut().skip(at).zip(with) {
        *to = *from;
    }
}

/// 値を尋ねる `ioctl`。`request` は読んだ `struct ifreq` で、返すのは書き戻す内容。
///
/// # 契約
/// - 拒む: 名前か番号の口が無ければ ENODEV、口はあるが番地の別名が違えば EADDRNOTAVAIL
/// - 後: 長さは `request` と同じ。名前から選ぶ命令は、値の欄の他には名前の欄の最後の 1 バイトだけを 0 にする @test(sake-linux-core interface::tests::answers_keep_the_rest)
pub fn answer(command: Command, request: &[u8], interfaces: &[Interface], layout: Layout) -> Result<Vec<u8>, Errno> {
    let mut written = request.to_vec();
    let name = name_of(request);
    let (interface, field) = match command {
        Command::Device(Field::Name) => {
            let index = request.get(NAME..).and_then(|rest| rest.first_chunk::<4>()).map(|bytes| u32::from_le_bytes(*bytes));
            let interface = interfaces.iter().find(|interface| Some(interface.index) == index).ok_or(Errno::NoDevice)?;
            // (名前は終わりの 0 まで書き、欄の残りは変えない)
            overwrite(&mut written, 0, &value(interface, Field::Name, layout));
            return Ok(written);
        }
        // (装置の命令は、`:` から後ろを除いた名前の口に)
        Command::Device(field) => {
            let device = name.split(|byte| *byte == b':').next().absent_default(Absent::Empty);
            (interfaces.iter().find(|interface| interface.name.as_bytes() == device).ok_or(Errno::NoDevice)?, field)
        }
        // (番地の命令は、番地の別名で選ぶ)
        Command::Internet(field) => {
            let Some(interface) = interfaces.iter().find(|interface| interface.name.as_bytes() == name) else {
                let device = name.split(|byte| *byte == b':').next().absent_default(Absent::Empty);
                return Err(if interfaces.iter().any(|interface| interface.name.as_bytes() == device) { Errno::AddressNotAvailable } else { Errno::NoDevice });
            };
            (interface, field)
        }
        Command::List | Command::SetDevice | Command::SetInternet => return Err(Errno::Invalid),
    };
    overwrite(&mut written, NAME - 1, &[0]);
    overwrite(&mut written, NAME, &value(interface, field, layout));
    Ok(written)
}

/// 口の並び (`SIOCGIFCONF`)。`room` は置き場の長さで、置き場の番地が無ければ `None`。返すのは、置き場へ書く内容と、
/// 答える長さ。
///
/// # 契約
/// - 後: 置き場には入るだけの項目を丸ごと、置き場が無ければ全部の長さを答える @test(sake-linux-core interface::tests::the_list_fits_the_room)
#[must_use]
pub fn list(interfaces: &[Interface], room: Option<i32>, layout: Layout) -> (Vec<u8>, usize) {
    let entry = |interface: &Interface| {
        let mut bytes = vec![0; layout.length()];
        overwrite(&mut bytes, 0, interface.name.as_bytes());
        overwrite(&mut bytes, NAME, &socket_address(interface.address));
        bytes
    };
    let Some(room) = room else { return (Vec::new(), interfaces.len().saturating_mul(layout.length())) };
    // (負の長さには何も書かない)
    let room = match usize::try_from(room) {
        Ok(room) => room,
        Err(std::num::TryFromIntError { .. }) => 0,
    };
    let fitting = room.checked_div(layout.length()).absent(Absent::PastEnd, 0);
    let written: Vec<u8> = interfaces.iter().take(fitting).flat_map(entry).collect();
    let length = written.len();
    (written, length)
}

#[cfg(test)]
mod tests;
