//! ビットマップの資源から画像の並びを作る関数 (ImageList_LoadImageA・ImageList_LoadImageW)。
//!
//! 日本語版の Windows 実機 (comctl32 5.82、guest/imageresload.golden) で測った決まり:
//! - LR_CREATEDIBSECTION を付けると、帯は資源の画素の深さ (24 か 32 ビット) の DIB セクションになる。
//! - ビットマップは user32 の LoadBitmap と同じ画面の色の装置のビットマップに読み、読めなければ NULL (最後のエラーは LoadImage が置いたもの)。
//! - 画像の幅は `cx` (0 ならビットマップの高さ) で、数は幅に入る数。画像の幅がビットマップより広ければ NULL。
//! - 印が無ければ並びは 16 色で、透かす色が `CLR_NONE` でなければマスクのある並びで、ImageList_AddMasked で足し、他は ImageList_Add で足す。読んだビットマップは消す。

use sake_ordered::BTreeMap;
use sake_core::end::Broken;
use sake_num::{Absent, OrAbsent};
use sake_gdi32_core::dc::Hgdi;
use sake_gdi32_core::strip::Grain;
use sake_gdi32_core::surface::Depth;
use sake_save::Save;
use sake_winapi::args::{Color, DataLength, Extent, Flags};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::cases::Comctl32Case;
use crate::imagelist::ink::{Bitmap, Cmd, Request, Script, Shape, Told};
use crate::imagelist::making::{self, SPARE, Next, add, add_masked, strips};
use crate::imagelist::{List, Lists};
use crate::layout::{Capacity, capacities};
use crate::pixels::CLR_NONE;

/// IMAGE_BITMAP。
const IMAGE_BITMAP: u32 = 0;

/// LR_CREATEDIBSECTION。
const LR_CREATEDIBSECTION: u32 = 0x2000;
/// ビットマップの資源の種類 (RT_BITMAP)。
const RT_BITMAP: u32 = 2;
/// 見出しのうち読むバイト数 (biSize から biBitCount の終わりまで)。
const HEAD: usize = 16;

/// 呼ぶ関数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Export {
    /// kernel32 の FindResourceA か FindResourceW。
    Find {
        /// W の関数か。
        wide: bool,
    },
    /// kernel32 の LoadResource。
    Resource,
    /// kernel32 の LockResource。
    Lock,
    /// user32 の LoadBitmapA か LoadBitmapW。
    Bitmap {
        /// W の関数か。
        wide: bool,
    },
}

/// 外への頼み。
#[derive(Debug, PartialEq, Eq)]
pub enum Loader {
    /// 関数を呼ぶ。
    Call {
        /// 関数。
        export: Export,
        /// 引数。
        args: Vec<u32>,
    },
    /// 帯を作って描く頼み。
    Ink(Request),
}

/// 頼みの答え。
#[derive(Debug, PartialEq, Eq)]
pub enum Loaded {
    /// [`Loader::Call`] の戻り値。
    Value(u32),
    /// [`Loader::Ink`] の答え。
    Ink(Told),
}

impl Ask for Loader {
    type Reply = Loaded;
}

/// 読んだビットマップから作る並びの形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Wanted {
    /// 画像の幅 (0 ならビットマップの高さ)。
    pub width: u32,
    /// 帯を伸ばすときに増やす数。
    pub grow: u32,
    /// 透かす色。
    pub color: u32,
    /// モジュール。
    pub instance: u32,
    /// 名前。
    pub name: u32,
    /// W の関数か。
    pub wide: bool,
    /// LR_CREATEDIBSECTION の読み込みで作る帯の画素の形 (他は `None`)。
    pub section: Option<Held>,
}

/// DIB セクションのまま帯にする画素の深さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Held {
    /// 24 ビット。
    Rgb24,
    /// 32 ビット。
    Rgb32,
}

impl Held {
    /// 帯の画素の形。
    const fn grain(self) -> Grain {
        match self {
            Self::Rgb24 => Grain::Section(Depth::Rgb24),
            Self::Rgb32 => Grain::Section(Depth::Rgb32),
        }
    }
}

/// 途中の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// FindResource が戻った。
    Found(Wanted),
    /// LoadResource が戻った。
    Held(Wanted),
    /// LockResource が戻った。
    Locked(Wanted),
    /// LoadBitmap が戻った。
    Loading(Wanted),
    /// ビットマップの形を尋ねた。
    Probing(Wanted, u32),
    /// 帯を作った。
    Striped(Wanted, u32, Box<List>),
    /// 並びを覚えた。
    Listed(Wanted, u32, u32),
    /// 画像を足す手順を頼んだ。
    Adding {
        /// 足した後の続き。
        next: Box<Next>,
        /// 読んだビットマップ。
        bitmap: u32,
        /// 並びのハンドル。
        handle: u32,
    },
    /// ビットマップを消した。答える。
    Done(Answered),
}

/// 終わりの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Answered {
    /// 戻り値。
    pub value: u32,
    /// 最後のエラーを ERROR_INVALID_HANDLE にするか。
    pub noted: bool,
}

/// 起こらないはずの状態。
const fn broken(what: &'static str) -> Halt {
    Halt::Broken(Broken::State(what))
}

/// ビットマップ `bitmap` を消してから `answered` を答える。
fn drop_bitmap(bitmap: u32, answered: Answered) -> Step<Loader, Stage> {
    let mut script = Script::default();
    script.push(Cmd::Delete(Bitmap::Held(Hgdi(bitmap))));
    Step::Ask(Loader::Ink(script.run("ImageList_LoadImage")), Stage::Done(answered))
}

/// 資源から作った並びが覚える ILC_* の印: 帯の画素のビット数 (DIB セクションのままでなければ 4) と、マスクがあれば ILC_MASK。
fn loaded_flags(section: Option<Held>, masked: bool) -> u32 {
    let bits = match section.map(Held::grain) {
        Some(Grain::Section(depth)) => u32::from(depth.bits()),
        Some(Grain::Screen | Grain::Mono) | None => 4,
    };
    bits | u32::from(masked)
}

/// LoadImage の後の帯を作る手順。
fn striped(wanted: Wanted, bitmap: u32, shape: Shape) -> Result<Step<Loader, Stage>, Halt> {
    let (width, height) = shape.size;
    let each = if wanted.width == 0 { height } else { wanted.width };
    if each == 0 || each > width {
        return Ok(drop_bitmap(bitmap, Answered { value: 0, noted: false }));
    }
    let grain = wanted.section.map(Held::grain).absent(Absent::Unset, Grain::Section(Depth::Indexed4));
    let count = width.checked_div(each).ok_or(broken("画像の幅"))?;
    let size = [each, height];
    let Capacity { initial: capacity, grow } = capacities(Capacity { initial: count, grow: wanted.grow });
    let masked = wanted.color != CLR_NONE;
    let mut script = Script::default();
    strips(&mut script, grain, masked, size, capacity.saturating_add(SPARE));
    let list = List { flags: Some(loaded_flags(wanted.section, masked)), size, count: 0, capacity, grow, grain, background: CLR_NONE, image: Hgdi(0), mask: masked.then_some(Hgdi(0)), untouched: true, overlays: BTreeMap::new(), blend: None };
    Ok(Step::Ask(Loader::Ink(script.run("ImageList_LoadImage")), Stage::Striped(wanted, bitmap, Box::new(list))))
}

/// 足す手順の一手を、続きを持った頼みにする。
fn relay(step: Step<Request, Next>, bitmap: u32, handle: u32) -> Result<Step<Loader, Stage>, Halt> {
    Ok(match step {
        Step::Ask(request, next) => Step::Ask(Loader::Ink(request), Stage::Adding { next: Box::new(next), bitmap, handle }),
        Step::Done(answer) => {
            let added = answer.value != making::NOT_ADDED;
            drop_bitmap(bitmap, Answered { value: if added { handle } else { 0 }, noted: answer.error.is_some() })
        }
    })
}

/// 関数の始め。
fn start(wide: bool, (instance, name, width, grow, color, kind, flags): Args) -> Result<Step<Loader, Stage>, Halt> {
    if kind.0 != IMAGE_BITMAP || flags.0 & !LR_CREATEDIBSECTION != 0 {
        return Err(Halt::Refused(Comctl32Case::LoadedKind.into()));
    }
    let width = u32::try_from(width.0).map_err(|_| Halt::Refused(Comctl32Case::LoadedKind.into()))?;
    let section = flags.0 & LR_CREATEDIBSECTION != 0;
    let wanted = Wanted { width, grow: grow.0, color: color.0, instance: instance.0, name: name.get(), wide, section: None };
    if !section {
        return Ok(load(wanted));
    }
    let args = vec![instance.0, name.get(), RT_BITMAP];
    Ok(Step::Ask(Loader::Call { export: Export::Find { wide }, args }, Stage::Found(wanted)))
}

/// user32 でビットマップを読む。
fn load(wanted: Wanted) -> Step<Loader, Stage> {
    let args = vec![wanted.instance, wanted.name];
    Step::Ask(Loader::Call { export: Export::Bitmap { wide: wanted.wide }, args }, Stage::Loading(wanted))
}

/// 番地 `at` のビットマップの資源の見出しから、帯にする画素の深さを読む。
fn held(state: &mut Lists<'_>, at: u32) -> Result<Held, Halt> {
    let head = state.guest.read::<HEAD>(Va::new(at))?;
    let size = u32::from_le_bytes([head[0], head[1], head[2], head[3]]);
    let height = i32::from_le_bytes([head[8], head[9], head[10], head[11]]);
    // 上から下の DIB と BITMAPCOREHEADER の DIB セクションは測っていない。
    if size < 40 || height < 0 {
        return Err(Halt::Refused(Comctl32Case::LoadedDepth.into()));
    }
    match u16::from_le_bytes([head[14], head[15]]) {
        24 => Ok(Held::Rgb24),
        32 => Ok(Held::Rgb32),
        _ => Err(Halt::Refused(Comctl32Case::LoadedDepth.into())),
    }
}

/// 頼みの後の続き。
fn resume(mut state: Lists<'_>, stage: Stage, reply: Loaded) -> Result<Step<Loader, Stage>, Halt> {
    match (stage, reply) {
        (Stage::Found(_) | Stage::Held(_) | Stage::Locked(_) | Stage::Loading(_), Loaded::Value(0)) => Ok(Step::Done(Answer::new(0))),
        (Stage::Found(wanted), Loaded::Value(found)) => Ok(Step::Ask(Loader::Call { export: Export::Resource, args: vec![wanted.instance, found] }, Stage::Held(wanted))),
        (Stage::Held(wanted), Loaded::Value(resource)) => Ok(Step::Ask(Loader::Call { export: Export::Lock, args: vec![resource] }, Stage::Locked(wanted))),
        (Stage::Locked(wanted), Loaded::Value(at)) => {
            let section = Some(held(&mut state, at)?);
            Ok(load(Wanted { section, ..wanted }))
        }
        (Stage::Loading(wanted), Loaded::Value(bitmap)) => {
            let probe = Request::Probe { api: "ImageList_LoadImage", bitmap: Hgdi(bitmap) };
            Ok(Step::Ask(Loader::Ink(probe), Stage::Probing(wanted, bitmap)))
        }
        (Stage::Probing(wanted, bitmap), Loaded::Ink(Told::Shape(shape))) => striped(wanted, bitmap, shape),
        (Stage::Striped(wanted, bitmap, mut list), Loaded::Ink(Told::Ran(ran))) => {
            list.image = *ran.first().ok_or(broken("作った帯"))?;
            if list.mask.is_some() {
                list.mask = Some(*ran.get(1).ok_or(broken("作った帯"))?);
            }
            Ok(Step::Ask(Loader::Ink(Request::Insert(*list)), Stage::Listed(wanted, bitmap, 0)))
        }
        (Stage::Listed(wanted, bitmap, 0), Loaded::Ink(Told::Handle(handle))) => {
            let probe = Request::Probe { api: "ImageList_LoadImage", bitmap: Hgdi(bitmap) };
            Ok(Step::Ask(Loader::Ink(probe), Stage::Listed(wanted, bitmap, handle)))
        }
        (Stage::Listed(wanted, bitmap, handle), Loaded::Ink(Told::Shape(shape))) => {
            let list = sake_winapi::args::ImageList(handle);
            let step = if wanted.color == CLR_NONE {
                add(&state, list, Hgdi(bitmap), 0, shape)?
            } else {
                add_masked(&state, list, Hgdi(bitmap), wanted.color, shape)?
            };
            relay(step, bitmap, handle)
        }
        (Stage::Adding { next, bitmap, handle }, Loaded::Ink(told)) => relay(making::resume(state, *next, told)?, bitmap, handle),
        (Stage::Done(Answered { value, noted }), Loaded::Ink(Told::Ran(_))) => Ok(Step::Done(if noted { Answer::fail(sake_winapi::error::WinError::INVALID_HANDLE, value) } else { Answer::new(value) })),
        (Stage::Found(_) | Stage::Held(_) | Stage::Locked(_) | Stage::Loading(_) | Stage::Probing(..) | Stage::Striped(..) | Stage::Listed(..) | Stage::Adding { .. } | Stage::Done(_), Loaded::Value(_) | Loaded::Ink(_)) => Err(broken("画像を読む続きと答え")),
    }
}

/// 引数。モジュール、名前、画像の幅、増やす数、透かす色、種類、読み方。
type Args = (sake_winapi::args::Handle, Va, Extent, DataLength, Color, Flags, Flags);

/// `ImageList_LoadImageA`・`ImageList_LoadImageW`。`WIDE` は W の関数か。
pub struct LoadImage<const WIDE: bool>;

impl<const WIDE: bool> Operation for LoadImage<WIDE> {
    type Args = Args;
    type State<'a> = Lists<'a>;
    type Ask = Loader;
    type Next = Stage;

    fn start(_: Lists<'_>, args: Args) -> Result<Step<Loader, Stage>, Halt> {
        start(WIDE, args)
    }

    fn resume(state: Lists<'_>, stage: Stage, reply: Loaded) -> Result<Step<Loader, Stage>, Halt> {
        resume(state, stage, reply)
    }
}
