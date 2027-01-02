//! ビットマップの資源から画像の並びを作る関数 (ImageList_LoadImageA・ImageList_LoadImageW)。
//!
//! 日本語版の Windows 実機 (comctl32 5.82、guest/imageresload.golden) で測った決まり:
//! - ビットマップは user32 の LoadBitmap と同じ画面の色の装置のビットマップに読み、読めなければ NULL (最後のエラーは LoadImage が置いたもの)。
//! - 画像の幅は `cx` (0 ならビットマップの高さ) で、数は幅に入る数。画像の幅がビットマップより広ければ NULL。
//! - 並びは 16 色で、透かす色が `CLR_NONE` でなければマスクのある並びで、ImageList_AddMasked で足し、他は ImageList_Add で足す。読んだビットマップは消す。

use sake_core::end::Broken;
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

/// 外への頼み。
#[derive(Debug, PartialEq, Eq)]
pub enum Loader {
    /// user32 の LoadBitmap を呼ぶ。
    Load {
        /// W の関数か。
        wide: bool,
        /// 引数。
        args: Vec<u32>,
    },
    /// 帯を作って描く頼み。
    Ink(Request),
}

/// 頼みの答え。
#[derive(Debug, PartialEq, Eq)]
pub enum Loaded {
    /// [`Loader::Load`] の戻り値。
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
}

/// 途中の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// LoadImage が戻った。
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

/// LoadImage の後の帯を作る手順。
fn striped(wanted: Wanted, bitmap: u32, shape: Shape) -> Result<Step<Loader, Stage>, Halt> {
    let (width, height) = shape.size;
    let each = if wanted.width == 0 { height } else { wanted.width };
    if each == 0 || each > width {
        return Ok(drop_bitmap(bitmap, Answered { value: 0, noted: false }));
    }
    let grain = Grain::Section(Depth::Indexed4);
    let count = width.checked_div(each).ok_or(broken("画像の幅"))?;
    let size = [each, height];
    let Capacity { initial: capacity, grow } = capacities(Capacity { initial: count, grow: wanted.grow });
    let masked = wanted.color != CLR_NONE;
    let mut script = Script::default();
    strips(&mut script, grain, masked, size, capacity.saturating_add(SPARE));
    let list = List { size, count: 0, capacity, grow, grain, background: CLR_NONE, image: Hgdi(0), mask: masked.then_some(Hgdi(0)), untouched: true, blend: None };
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
    if kind.0 != IMAGE_BITMAP || flags.0 != 0 {
        return Err(Halt::Refused(Comctl32Case::LoadedKind.into()));
    }
    let width = u32::try_from(width.0).map_err(|_| Halt::Refused(Comctl32Case::LoadedKind.into()))?;
    let wanted = Wanted { width, grow: grow.0, color: color.0 };
    let args = vec![instance.0, name.get()];
    Ok(Step::Ask(Loader::Load { wide, args }, Stage::Loading(wanted)))
}

/// 頼みの後の続き。
fn resume(state: Lists<'_>, stage: Stage, reply: Loaded) -> Result<Step<Loader, Stage>, Halt> {
    match (stage, reply) {
        (Stage::Loading(_), Loaded::Value(0)) => Ok(Step::Done(Answer::new(0))),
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
        (Stage::Loading(_) | Stage::Probing(..) | Stage::Striped(..) | Stage::Listed(..) | Stage::Adding { .. } | Stage::Done(_), Loaded::Value(_) | Loaded::Ink(_)) => Err(broken("画像を読む続きと答え")),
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
