//! D3DXCreateFont の装置の呼び出しの順。
//!
//! 装置を AddRef し、Direct3D 9Ex かを聞き、グリフのテクスチャの要件を D3DXCheckTextureRequirements と同じ呼び出しで二度確かめる。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use crate::texture::{self, Supported};

/// D3DPOOL_MANAGED のテクスチャに使う形式 (D3DFMT_A8R8G8B8)。
const GLYPH_FORMAT: u32 = 21;
/// D3DRTYPE_TEXTURE。
const TEXTURE_RESOURCE: u32 = 3;
/// 要件を確かめる回数。
const CHECKS: u32 = 2;
/// D3DCAPS9 のバイト数。
const CAPS_BYTES: usize = 304;
/// D3DDISPLAYMODE のバイト数。
const MODE_BYTES: usize = 16;
/// IID_IDirect3DDevice9Ex。
const DEVICE9EX: [u32; 4] = [0xB18B_10CE, 0x405A_2649, 0xF795_0F87, 0x3A31_D477];

/// 装置の IDirect3D9 と、CheckDeviceFormat に渡す値。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Unit {
    /// IDirect3D9。
    #[save(1)]
    pub factory: u32,
    /// AdapterOrdinal。
    #[save(2)]
    pub adapter: u32,
    /// DeviceType。
    #[save(3)]
    pub kind: u32,
    /// 画面の形式。
    #[save(4)]
    pub display: u32,
}

/// 呼び出し一つ分の状態。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub enum Step {
    /// 装置の AddRef。
    #[default]
    #[save(1)]
    Held,
    /// 9Ex の装置かの問い合わせ。`checks` は残りの確かめの回数。
    #[save(2)]
    Extended {
        /// 残り。
        #[save(1)]
        checks: u32,
        /// 要件の中の問い合わせか。
        #[save(2)]
        inside: bool,
    },
    /// GetDirect3D。
    #[save(3)]
    Factory {
        /// 残り。
        #[save(1)]
        checks: u32,
    },
    /// 一度目の GetDeviceCaps。
    #[save(4)]
    Caps {
        /// 残り。
        #[save(1)]
        checks: u32,
        /// IDirect3D9。
        #[save(2)]
        factory: u32,
    },
    /// GetDisplayMode。
    #[save(5)]
    Mode {
        /// 残り。
        #[save(1)]
        checks: u32,
        /// 値。
        #[save(2)]
        unit: Unit,
    },
    /// CheckDeviceFormat。
    #[save(6)]
    Format {
        /// 残り。
        #[save(1)]
        checks: u32,
        /// 値。
        #[save(2)]
        unit: Unit,
        /// 形式の番号。
        #[save(3)]
        number: u32,
        /// 使える形式の印。
        #[save(4)]
        supported: u64,
    },
    /// IDirect3D9 の Release。
    #[save(7)]
    Freed {
        /// 残り。
        #[save(1)]
        checks: u32,
        /// 使える形式の印。
        #[save(2)]
        supported: u64,
    },
    /// 二度目の GetDeviceCaps。
    #[save(8)]
    Limits {
        /// 残り。
        #[save(1)]
        checks: u32,
    },
}

/// 次に呼ぶもの。引数は [`Given`](crate::sprite::operation::Given) にする前の語とブロックの大きさ。
#[derive(Debug, PartialEq, Eq)]
pub enum Asked {
    /// 装置の方法。
    Device {
        /// 欄。
        slot: u32,
        /// 引数。
        args: Vec<Passed>,
    },
    /// IDirect3D9 の方法。
    Factory {
        /// 相手。
        factory: u32,
        /// 欄。
        slot: u32,
        /// 引数。
        args: Vec<Passed>,
    },
}

/// 引数一つ。
#[derive(Debug, PartialEq, Eq)]
pub enum Passed {
    /// 値。
    Value(u32),
    /// 0 で埋めた書き戻し先。
    Room(usize),
    /// 中身。
    Words([u32; 4]),
}

/// 呼び出しが戻った後。
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// 次を呼ぶ。
    Call(Asked, Step),
    /// 確かめ終えた。フォントを作る。
    Done,
    /// 9Ex の装置。
    Extended,
    /// 装置に使える形式が無い。
    NoFormat,
}

/// 戻りの読み方。
pub struct Returned<'a> {
    /// 戻り値。
    pub result: u32,
    /// 書き戻し先の中身。
    pub contents: &'a [Vec<u8>],
}

impl Returned<'_> {
    fn succeeded(&self) -> bool {
        self.result.cast_signed() >= 0
    }

    fn word(&self, at: usize) -> u32 {
        self.contents.last().and_then(|block| block.as_chunks::<4>().0.get(at)).map(|bytes| u32::from_le_bytes(*bytes)).absent(Absent::PastEnd, 0)
    }
}

/// IUnknown の QueryInterface の欄。
const QUERY_INTERFACE: u32 = 0;
/// IUnknown の AddRef の欄。
const ADD_REF: u32 = 1;
/// IDirect3D9 の表の Release の欄。
const RELEASE: u32 = 2;
/// IDirect3DDevice9 の表の GetDirect3D の欄。
const GET_DIRECT3D: u32 = 6;
/// IDirect3DDevice9 の表の GetDeviceCaps の欄。
const GET_DEVICE_CAPS: u32 = 7;
/// IDirect3DDevice9 の表の GetDisplayMode の欄。
const GET_DISPLAY_MODE: u32 = 8;
/// IDirect3D9 の表の CheckDeviceFormat の欄。
const CHECK_DEVICE_FORMAT: u32 = 10;

fn device(slot: u32, args: Vec<Passed>) -> Asked {
    Asked::Device { slot, args }
}

fn extended(checks: u32, inside: bool) -> Outcome {
    let args = vec![Passed::Words(DEVICE9EX), Passed::Room(4)];
    Outcome::Call(device(QUERY_INTERFACE, args), Step::Extended { checks, inside })
}

fn format_question(unit: Unit, checks: u32, number: u32, supported: u64) -> Outcome {
    let format = usize::try_from(number).ok().and_then(|at| texture::FORMATS.get(at)).copied();
    let Some(format) = format else { return Outcome::NoFormat };
    let args = [unit.adapter, unit.kind, unit.display, 0, TEXTURE_RESOURCE, format].map(Passed::Value).into();
    Outcome::Call(Asked::Factory { factory: unit.factory, slot: CHECK_DEVICE_FORMAT, args }, Step::Format { checks, unit, number, supported })
}

/// 初めの呼び出し (装置の AddRef)。
#[must_use]
pub fn first() -> (Asked, Step) {
    (device(ADD_REF, Vec::new()), Step::Held)
}

/// `step` の呼び出しが `back` で戻った後。
#[must_use]
pub fn next(step: Step, back: &Returned<'_>) -> Outcome {
    match step {
        Step::Held => extended(CHECKS, false),
        Step::Extended { .. } if back.succeeded() => Outcome::Extended,
        Step::Extended { checks, inside: false } => extended(checks, true),
        Step::Extended { checks, inside: true } => Outcome::Call(device(GET_DIRECT3D, vec![Passed::Room(4)]), Step::Factory { checks }),
        Step::Factory { checks } => {
            if !back.succeeded() {
                return Outcome::NoFormat;
            }
            Outcome::Call(device(GET_DEVICE_CAPS, vec![Passed::Room(CAPS_BYTES)]), Step::Caps { checks, factory: back.word(0) })
        }
        Step::Caps { checks, factory } => {
            let unit = Unit { factory, adapter: back.word(1), kind: back.word(0), display: 0 };
            let args = vec![Passed::Value(0), Passed::Room(MODE_BYTES)];
            Outcome::Call(device(GET_DISPLAY_MODE, args), Step::Mode { checks, unit })
        }
        Step::Mode { checks, unit } => format_question(Unit { display: back.word(3), ..unit }, checks, 0, 0),
        Step::Format { checks, unit, number, supported } => {
            let supported = if back.succeeded() { Supported(supported).with(number) } else { Supported(supported) };
            match texture::next_question(texture::Question { requested: GLYPH_FORMAT, number }, back.succeeded()) {
                Some(next) => format_question(unit, checks, next, supported.0),
                None => Outcome::Call(Asked::Factory { factory: unit.factory, slot: RELEASE, args: Vec::new() }, Step::Freed { checks, supported: supported.0 }),
            }
        }
        Step::Freed { checks, supported } => match texture::choose(GLYPH_FORMAT, Supported(supported)) {
            Some(_) => Outcome::Call(device(GET_DEVICE_CAPS, vec![Passed::Room(CAPS_BYTES)]), Step::Limits { checks }),
            None => Outcome::NoFormat,
        },
        Step::Limits { checks } => match checks.saturating_sub(1) {
            0 => Outcome::Done,
            left => extended(left, true),
        },
    }
}
