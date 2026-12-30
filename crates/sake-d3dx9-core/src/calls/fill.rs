//! D3DXFillTexture: テクスチャの全ての段の全ての画素について、ゲストの関数を呼んで色を書く。
//!
//! 呼ぶ順は Windows と同じで、段の数と段 0 の情報を聞き、段ごとに面を取ってロックし、左から右へ上の行から関数を呼ぶ。面を解くのは
//! 次の段の面を取った後。関数に渡す色の置き場は段 0 の一行分だけで、列ごとに使い回すので、関数は一つ上の行 (段の最初の行は前の段の最後の
//! 行) に自分の書いた値を読める (guest/d3dxfill.golden)。位置と画素の計算は [`crate::fill`] にある。

use sake_core::end::Broken;
use sake_geom::{Point, Size};
use sake_num::host_len;
use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Argument, Invoke, Reporting, Returned};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{Need, method, refused};
use crate::address::Stride;
use crate::cases::D3dx9Case;
use crate::fill::{VECTOR, colors_length, row, sample};
use crate::load::Format;

#[cfg(test)]
mod tests;

/// D3DERR_INVALIDCALL。
const INVALIDCALL: u32 = 0x8876_086C;
/// D3DLOCK_NOSYSLOCK。
const NOSYSLOCK: u32 = 0x800;
/// IUnknown の方法の番号。
const ADD_REF: u32 = 1;
const RELEASE: u32 = 2;
/// IDirect3DTexture9 の方法の番号。
const GET_LEVEL_COUNT: u32 = 13;
const GET_LEVEL_DESC: u32 = 17;
const GET_SURFACE_LEVEL: u32 = 18;
/// IDirect3DSurface9 の方法の番号。
const GET_DESC: u32 = 12;
const LOCK_RECT: u32 = 13;
const UNLOCK_RECT: u32 = 14;
/// 直し方を測った形式の D3DFORMAT。
const MEASURED: [u32; 10] = [21, 22, 23, 24, 25, 26, 28, 31, 50, 51];
/// D3DSURFACE_DESC のバイト数。
const DESC_BYTES: usize = 8 * 4;

/// 呼び出しの引数と進み具合。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Job {
    /// テクスチャ。
    texture: u32,
    /// 画素ごとに呼ぶ関数。
    function: u32,
    /// 関数にそのまま渡す値。
    data: u32,
    /// 段の数。
    levels: u32,
    /// 書いている段。
    level: u32,
    /// 関数が色を書く一行分の置き場 (まだ取っていなければ 0) と、そのバイト数。
    colors: u32,
    room: u32,
    /// 書いている面。
    surface: u32,
    /// 書いている面の形式と大きさとロックで分かったこと。
    target: Locked,
    /// 次に関数を呼ぶ画素。
    at: Point<u32>,
}

/// ロックした面。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Locked {
    /// D3DFORMAT。
    format: u32,
    /// 大きさ。
    size: Size<u32>,
    /// 一行目の番地。
    bits: u32,
    /// 行の間。
    pitch: u32,
}

/// 何を待っているか。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Waiting {
    /// GetLevelCount。
    Counted,
    /// 段 0 の一度目の GetLevelDesc。
    First,
    /// 段 0 の二度目の GetLevelDesc。
    Second,
    /// 色の置き場のブロック。
    Colors {
        /// 置き場のバイト数。
        room: u32,
    },
    /// 次の段の GetLevelDesc。
    Described,
    /// GetSurfaceLevel。
    Surfaced,
    /// 前の段の面の UnlockRect。
    Unlocked {
        /// 次に書く面。
        next: u32,
    },
    /// 前の段の面の Release。
    Dropped {
        /// 次に書く面。
        next: u32,
    },
    /// 面の GetDesc。
    Desc,
    /// LockRect。
    Locking,
    /// AddRef。
    Held,
    /// ゲストの関数。
    Called,
    /// 段の終わりの Release。
    Filled,
    /// 最後の段の UnlockRect。
    LastUnlocked,
    /// 最後の段の Release。
    Done,
    /// 置き場を返した。
    Freed,
}

/// 続き。
#[derive(Clone, Copy, Debug, Save)]
pub struct Filling {
    job: Job,
    waiting: Waiting,
}

type Next = Result<Step<Need, Filling>, Halt>;

/// 戻りの中身の `at` 番目の語。
fn word(reply: &Returned, at: usize) -> Result<u32, Halt> {
    let found = reply.blocks.first().and_then(|block| block.as_chunks::<4>().0.get(at));
    found.map(|bytes| u32::from_le_bytes(*bytes)).ok_or(Halt::Broken(Broken::State("テクスチャに渡した中身が戻っていない")))
}

/// 物 `object` の仮想関数 `number` の呼び出し。
fn called(guest: &mut Guest<'_>, object: u32, number: u32, rest: Vec<Argument>) -> Result<Invoke, Halt> {
    let target = method(guest, object, number)?;
    let mut args = vec![Argument::Value(object)];
    args.extend(rest);
    Ok(Invoke { target, args })
}

/// 物 `object` の仮想関数を呼んで `waiting` を待つ。
fn invoke(guest: &mut Guest<'_>, job: Job, (object, number): (u32, u32), rest: Vec<Argument>, waiting: Waiting) -> Next {
    Ok(Step::Ask(Need::Call(called(guest, object, number, rest)?), Filling { job, waiting }))
}

fn level_desc(guest: &mut Guest<'_>, job: Job, waiting: Waiting) -> Next {
    let args = vec![Argument::Value(job.level), Argument::Block(vec![0; DESC_BYTES])];
    invoke(guest, job, (job.texture, GET_LEVEL_DESC), args, waiting)
}

fn surface_level(guest: &mut Guest<'_>, job: Job) -> Next {
    let args = vec![Argument::Value(job.level), Argument::Block(vec![0; 4])];
    invoke(guest, job, (job.texture, GET_SURFACE_LEVEL), args, Waiting::Surfaced)
}

fn surface_desc(guest: &mut Guest<'_>, job: Job) -> Next {
    invoke(guest, job, (job.surface, GET_DESC), vec![Argument::Block(vec![0; DESC_BYTES])], Waiting::Desc)
}

/// いまの画素について関数を呼ぶ。
fn call(job: Job) -> Next {
    let taken = sample(job.at, job.target.size);
    let pair = |values: [f32; 2]| Argument::Block(values.iter().flat_map(|value| value.to_le_bytes()).collect());
    let out = Stride { base: job.colors, step: VECTOR }.at(job.at.x);
    let args = vec![Argument::Value(out), pair(taken.coordinate), pair(taken.texel), Argument::Value(job.data)];
    Ok(Step::Ask(Need::Call(Invoke { target: job.function, args }), Filling { job, waiting: Waiting::Called }))
}

/// 面の説明から、面をロックする。
fn lock(guest: &mut Guest<'_>, job: Job, reply: &Returned) -> Next {
    let [format, width, height] = [word(reply, 0)?, word(reply, 6)?, word(reply, 7)?];
    if !MEASURED.contains(&format) {
        return Err(refused(D3dx9Case::UnmeasuredSurfaceFormat));
    }
    if height == 0 || colors_length(width).is_none_or(|length| length > job.room) {
        return Err(refused(D3dx9Case::UnmeasuredFill));
    }
    let target = Locked { format, size: Size { width, height }, bits: 0, pitch: 0 };
    let args = vec![Argument::Block(vec![0; 8]), Argument::Value(0), Argument::Value(NOSYSLOCK)];
    invoke(guest, Job { target, ..job }, (job.surface, LOCK_RECT), args, Waiting::Locking)
}

/// 関数が戻った。行の終わりなら面に書き、次の画素を呼ぶか段を終える。
fn advance(guest: &mut Guest<'_>, job: Job) -> Next {
    let Size { width, height } = job.target.size;
    let x = job.at.x.saturating_add(1);
    if x < width {
        let at = Point { x, ..job.at };
        return call(Job { at, ..job });
    }
    let format = Format::from_code(job.target.format).ok_or_else(|| refused(D3dx9Case::UnmeasuredSurfaceFormat))?;
    let length = colors_length(width).ok_or(Halt::Broken(Broken::State("幅が 0 の段")))?;
    let vectors = guest.read_vec(Va::new(job.colors), host_len(length))?;
    let made = row(format, job.at.y, &vectors);
    let at = Stride { base: job.target.bits, step: job.target.pitch }.at(job.at.y);
    if let Some(pixels) = made.get(..host_len(format.row_bytes(width))) {
        guest.write(Va::new(at), pixels)?;
    }
    let y = job.at.y.saturating_add(1);
    if y < height {
        return call(Job { at: Point { x: 0, y }, ..job });
    }
    invoke(guest, job, (job.surface, RELEASE), Vec::new(), Waiting::Filled)
}

/// D3DXFillTexture。
pub struct FillTexture;

impl Operation for FillTexture {
    type Args = (ComObject, Va, Va);
    type State<'a> = Guest<'a>;
    type Ask = Need;
    type Next = Filling;

    /// # 契約
    /// - 拒む: テクスチャの方法の番地を読めなければ access violation
    /// - 後: テクスチャか関数が NULL なら D3DERR_INVALIDCALL。他は段の数を聞く @test(tests::every_pixel_is_asked_for_and_written)
    fn start(mut guest: Guest<'_>, (texture, function, data): (ComObject, Va, Va)) -> Next {
        if texture.0 == 0 || function.get() == 0 {
            return Ok(Step::Done(Answer::new(INVALIDCALL)));
        }
        let job = Job { texture: texture.0, function: function.get(), data: data.get(), levels: 0, level: 0, colors: 0, room: 0, surface: 0, target: Locked::default(), at: Point::default() };
        invoke(&mut guest, job, (texture.0, GET_LEVEL_COUNT), Vec::new(), Waiting::Counted)
    }

    /// # 契約
    /// - 拒む: 測っていない形式と大きさ、ロックできない面は止まる。読み書きできない番地は access violation
    /// - 後: 全ての画素を関数の返した色にして、置き場を返して D3D_OK @test(tests::every_pixel_is_asked_for_and_written)
    fn resume(mut guest: Guest<'_>, Filling { job, waiting }: Filling, reply: Returned) -> Next {
        let guest = &mut guest;
        let failed = reply.value.cast_signed() < 0;
        match waiting {
            Waiting::Counted => level_desc(guest, Job { levels: reply.value, ..job }, Waiting::First),
            Waiting::First => level_desc(guest, job, Waiting::Second),
            Waiting::Second => {
                let room = colors_length(word(&reply, 6)?).filter(|_| job.levels != 0).ok_or_else(|| refused(D3dx9Case::UnmeasuredFill))?;
                Ok(Step::Ask(Need::Take(room), Filling { job, waiting: Waiting::Colors { room } }))
            }
            Waiting::Colors { room } => {
                // 最初の行の読む値は Windows ではヒープの残りで決まらないので、0 にする。
                guest.write(Va::new(reply.value), &vec![0; host_len(room)])?;
                surface_level(guest, Job { colors: reply.value, room, ..job })
            }
            Waiting::Described => surface_level(guest, job),
            Waiting::Surfaced => {
                if failed {
                    return Err(refused(D3dx9Case::UnmeasuredFill));
                }
                let next = word(&reply, 0)?;
                if job.level == 0 {
                    surface_desc(guest, Job { surface: next, ..job })
                } else {
                    invoke(guest, job, (job.surface, UNLOCK_RECT), Vec::new(), Waiting::Unlocked { next })
                }
            }
            Waiting::Unlocked { next } => invoke(guest, job, (job.surface, RELEASE), Vec::new(), Waiting::Dropped { next }),
            Waiting::Dropped { next } => surface_desc(guest, Job { surface: next, ..job }),
            Waiting::Desc => lock(guest, job, &reply),
            Waiting::Locking => {
                if failed {
                    return Err(refused(D3dx9Case::UnlockableSurface));
                }
                let target = Locked { pitch: word(&reply, 0)?, bits: word(&reply, 1)?, ..job.target };
                invoke(guest, Job { target, ..job }, (job.surface, ADD_REF), Vec::new(), Waiting::Held)
            }
            // 実機は面をロックできると、最後のエラーに ERROR_MOD_NOT_FOUND を残す (guest/d3dxfill.golden)。
            Waiting::Held => {
                let Step::Ask(Need::Call(invoke), filling) = call(Job { at: Point::default(), ..job })? else { return Err(Halt::Broken(Broken::State("塗る関数の呼び出し"))) };
                Ok(Step::Ask(Need::Report(Reporting { error: Some(WinError::MOD_NOT_FOUND.number()), invoke }), filling))
            }
            Waiting::Called => advance(guest, job),
            Waiting::Filled => {
                let level = job.level.saturating_add(1);
                if level < job.levels {
                    level_desc(guest, Job { level, ..job }, Waiting::Described)
                } else {
                    invoke(guest, job, (job.surface, UNLOCK_RECT), Vec::new(), Waiting::LastUnlocked)
                }
            }
            Waiting::LastUnlocked => invoke(guest, job, (job.surface, RELEASE), Vec::new(), Waiting::Done),
            Waiting::Done => Ok(Step::Ask(Need::Return(job.colors), Filling { job, waiting: Waiting::Freed })),
            Waiting::Freed => Ok(Step::Done(Answer::new(0))),
        }
    }
}
