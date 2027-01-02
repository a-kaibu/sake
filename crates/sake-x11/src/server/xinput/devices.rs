//! 入力の装置の表 (Xvfb の持つもの) と `XIQueryDevice`。

use sake_geom::Point;
use sake_num::{Absent, OrAbsent as _};

use super::events;
use crate::server::input::Pointer;
use crate::server::{Client, Code, Fail, Server};
use crate::wire::{Fields, Writer};

pub(super) use super::events::POINTER;

/// 装置の役。
#[derive(Clone, Copy)]
enum Use {
    MasterPointer,
    MasterKeyboard,
    SlavePointer,
    SlaveKeyboard,
}

impl Use {
    const fn number(self) -> u16 {
        match self {
            Use::MasterPointer => 1,
            Use::MasterKeyboard => 2,
            Use::SlavePointer => 3,
            Use::SlaveKeyboard => 4,
        }
    }
}

/// 装置の持つもの。
#[derive(Clone, Copy)]
enum Has {
    /// ボタンと、x と y の軸。軸の値は `axes` の指す位置。
    Buttons { count: u16, axes: Axes },
    Keys,
}

/// 軸の値の出所。
#[derive(Clone, Copy)]
enum Axes {
    /// 画面のポインタの位置。
    Pointer,
    /// 入力の装置が最後に指した位置。
    Touched,
    /// 動かしていない装置は 0。
    Still,
}

struct Device {
    id: u16,
    role: Use,
    attached: u16,
    name: &'static str,
    kind: Option<&'static str>,
    has: Has,
}

const DEVICES: [Device; 6] = [
    Device { id: POINTER, role: Use::MasterPointer, attached: 3, name: "Virtual core pointer", kind: None, has: Has::Buttons { count: 10, axes: Axes::Pointer } },
    Device { id: 3, role: Use::MasterKeyboard, attached: POINTER, name: "Virtual core keyboard", kind: None, has: Has::Keys },
    Device { id: 4, role: Use::SlavePointer, attached: POINTER, name: "Virtual core XTEST pointer", kind: None, has: Has::Buttons { count: 10, axes: Axes::Touched } },
    Device { id: 5, role: Use::SlaveKeyboard, attached: 3, name: "Virtual core XTEST keyboard", kind: None, has: Has::Keys },
    Device { id: 6, role: Use::SlavePointer, attached: POINTER, name: "Xvfb mouse", kind: Some("MOUSE"), has: Has::Buttons { count: 3, axes: Axes::Still } },
    Device { id: 7, role: Use::SlaveKeyboard, attached: 3, name: "Xvfb keyboard", kind: Some("KEYBOARD"), has: Has::Keys },
];

/// XInput 1 と XKB が装置について答えること。
pub(in crate::server) struct Listed {
    pub(in crate::server) id: u16,
    pub(in crate::server) name: &'static str,
    /// `XListInputDevices` の使い方の番号。中核のポインタ・キーボード、足したキーボード・ポインタの順に 0・1・3・4。
    pub(in crate::server) usage: u8,
    /// 装置の種類の名前の atom。中核と XTEST の装置には無い。
    pub(in crate::server) kind: Option<&'static str>,
    /// ボタンの数。キーボードには無い。
    pub(in crate::server) buttons: Option<u16>,
}

/// 番号の順の装置。
pub(in crate::server) fn listed() -> Vec<Listed> {
    let mut found = Vec::new();
    for device in &DEVICES {
        let usage = match device.role {
            Use::MasterPointer => 0,
            Use::MasterKeyboard => 1,
            Use::SlaveKeyboard => 3,
            Use::SlavePointer => 4,
        };
        let buttons = match device.has {
            Has::Buttons { count, .. } => Some(count),
            Has::Keys => None,
        };
        found.push(Listed { id: device.id, name: device.name, usage, kind: device.kind, buttons });
    }
    found
}

/// 装置の番号があるか。
pub(super) fn exists(id: u16) -> bool {
    DEVICES.iter().any(|device| device.id == id)
}

/// ボタンの名前 (番号の順。名前の無いボタンは 0)。
const BUTTONS: [&str; 7] = ["Button Left", "Button Middle", "Button Right", "Button Wheel Up", "Button Wheel Down", "Button Horiz Wheel Left", "Button Horiz Wheel Right"];
/// 一番小さいキーと、キーの数。
const KEYS: (u32, u16) = (8, 248);

/// 名前の番号を並べるための表。
struct Labels {
    buttons: [u32; 7],
    axes: [u32; 2],
}

impl Server {
    /// 中核の装置 `master` の持つものが、XTEST の装置のものに変わった。
    pub(super) fn xi_changed(&mut self, client: Client, master: u16) {
        let Some(device) = DEVICES.iter().find(|device| device.id == master) else { return };
        let source = if master == events::POINTER { events::XTEST_POINTER } else { events::XTEST_KEYBOARD };
        let labels = self.labels();
        let pointer = self.pointer;
        self.generic(client, (events::CHANGED, master), |out| {
            // 理由は装置の切り替え (`XISlaveSwitch`)。
            classes(out.u16(class_count(device)).u16(source).u8(1).zeros(11), device, source, &labels, pointer, ValueOrder::Server)
        });
    }

    fn labels(&self) -> Labels {
        let number = |name: &str| self.atoms.find(name.as_bytes()).map_or(0, |atom| atom.0);
        Labels { buttons: BUTTONS.map(number), axes: ["Rel X", "Rel Y"].map(number) }
    }

    /// `XIQueryDevice`。番号 0 は全て、1 は中核の二つ。
    pub(super) fn xi_query_device(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let asked = fields.u16()?;
        fields.skip(2)?;
        fields.done()?;
        let chosen: Vec<&Device> = DEVICES
            .iter()
            .filter(|device| match asked {
                0 => true,
                1 => matches!(device.role, Use::MasterPointer | Use::MasterKeyboard),
                one => device.id == one,
            })
            .collect();
        if chosen.is_empty() {
            return Err(Fail::Error(Code::Device, u32::from(asked)));
        }
        let labels = self.labels();
        let pointer = self.pointer;
        let count = u16::try_from(chosen.len()).map_err(|_| Fail::Error(Code::Value, u32::from(asked)))?;
        self.reply(client, 48, |mut out| {
            out = out.u16(count).zeros(22);
            for device in chosen {
                out = described(out, device, &labels, pointer);
            }
            out
        });
        Ok(())
    }
}

fn length(bytes: usize) -> u16 {
    sake_num::Clamped::clamped(bytes / 4)
}

/// 装置一つ分の `xXIDeviceInfo` と、その持つものの並び。
fn described(out: Writer, device: &Device, labels: &Labels, pointer: Pointer) -> Writer {
    let name = sake_num::Clamped::clamped(device.name.len());
    let out = out.u16(device.id).u16(device.role.number()).u16(device.attached).u16(class_count(device)).u16(name).u8(1).u8(0).padded(device.name.as_bytes());
    classes(out, device, device.id, labels, pointer, ValueOrder::Client)
}

const fn class_count(device: &Device) -> u16 {
    match device.has {
        Has::Buttons { .. } => 3,
        Has::Keys => 1,
    }
}

/// 軸の今の値を書くバイトの順。Xorg は `DeviceChanged` の値の欄だけを、相手の順に直さず自分の順 (小さい方が先) で送る。
#[derive(Clone, Copy)]
enum ValueOrder {
    Client,
    Server,
}

/// 装置の持つものの並び。`source` は持つものを出した装置。
fn classes(out: Writer, device: &Device, source: u16, labels: &Labels, pointer: Pointer, order: ValueOrder) -> Writer {
    match device.has {
        Has::Keys => keys(out, source),
        Has::Buttons { count, axes } => {
            let at = match axes {
                Axes::Pointer => pointer.at,
                Axes::Touched => pointer.touched,
                Axes::Still => Point { x: 0, y: 0 },
            };
            valuators(buttons(out, source, count, labels), source, (at, order), labels)
        }
    }
}

/// キーの並び。長さは 4 バイト単位で、見出し 2 つ分とキー一つずつ。
fn keys(out: Writer, device: u16) -> Writer {
    let (first, count) = KEYS;
    let mut out = out.u16(0).u16(count.saturating_add(2)).u16(device).u16(count);
    for key in (first..).take(usize::from(count)) {
        out = out.u32(key);
    }
    out
}

/// ボタンの並び。押されているボタンの旗の後に、ボタンの名前。
fn buttons(out: Writer, device: u16, count: u16, labels: &Labels) -> Writer {
    let mask = usize::from(count).div_ceil(32);
    let units = length(8_usize.saturating_add(mask.saturating_add(usize::from(count)).saturating_mul(4)));
    let mut out = out.u16(1).u16(units).u16(device).u16(count).zeros(mask.saturating_mul(4));
    for button in 0..usize::from(count) {
        // 名前の無いボタンは、名前の atom が 0。
        out = out.u32(*labels.buttons.get(button).absent(Absent::PastEnd, &0));
    }
    out
}

/// x と y の軸。値は FP3232 で、下限と上限は -1。
fn valuators(mut out: Writer, device: u16, (at, order): (Point<i32>, ValueOrder), labels: &Labels) -> Writer {
    for (number, (label, value)) in (0_u16..).zip(labels.axes.into_iter().zip([at.x, at.y])) {
        out = out.u16(2).u16(11).u16(device).u16(number).u32(label);
        for whole in [-1, -1] {
            out = out.u32(i32::cast_unsigned(whole)).u32(0);
        }
        out = match order {
            ValueOrder::Client => out.u32(i32::cast_unsigned(value)),
            ValueOrder::Server => out.raw(&value.to_le_bytes()),
        }
        .u32(0);
        out = out.u32(0).u8(0).zeros(3);
    }
    out
}
