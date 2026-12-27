//! D3DXFillTexture: テクスチャの全ての段の全ての画素について、ゲストの関数を呼んで色を書く。
//!
//! 呼ぶ順は Windows と同じで、段の数と段 0 の情報を聞き、段ごとに面を取ってロックし、左から右へ上の行から関数を呼ぶ。面を解くのは
//! 次の段の面を取った後。関数に渡す色の置き場は段 0 の一行分だけで、列ごとに使い回すので、関数は一つ上の行 (段の最初の行は前の段の最後の
//! 行) に自分の書いた値を読める (guest/d3dxfill.golden)。位置と画素の計算は [`sake_d3dx9_core::fill`] にある。

use sake_geom::{Point, Size};
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::ComObject;
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::leaf;
use sake::win::state;
use sake_d3dx9_core::address::Stride;
use sake_d3dx9_core::fill;
use sake_d3dx9_core::load::Format;
use sake_save::Save;

use super::load::write_rows;
use super::{D3dx9, cases::D3dx9Case, profile::Asked};

/// 実装している d3dx9 の関数。
pub static APIS: [Api; 1] = [api!(D3dx9, "D3DXFillTexture", fill_texture)];

const NAME: &str = "D3DXFillTexture";
const INVALIDCALL: u32 = 0x8876_086C;
/// D3DLOCK_NOSYSLOCK。
const NOSYSLOCK: u32 = 0x800;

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

/// 呼び出しの続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Job {
    /// テクスチャ。
    #[save(1)]
    texture: u32,
    /// 画素ごとに呼ぶ関数。
    #[save(2)]
    function: u32,
    /// 関数にそのまま渡す値。
    #[save(3)]
    data: u32,
    /// 次に戻る所。
    #[save(4)]
    step: Step,
    /// 段の数。
    #[save(5)]
    levels: u32,
    /// 書いている段。
    #[save(6)]
    level: u32,
    /// 関数が色を書く一行分の置き場 (0 はまだ取っていない)。
    #[save(7)]
    colors: u32,
    /// 書いている面。
    #[save(8)]
    surface: u32,
    /// 書いている面の形式と大きさとロックで分かったこと。
    #[save(9)]
    target: Target,
    /// 次に関数を呼ぶ画素。
    #[save(10)]
    at: Point<u32>,
}

/// ロックした面。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Target {
    /// D3DFORMAT。
    #[save(1)]
    format: u32,
    /// 大きさ。
    #[save(2)]
    size: Size<u32>,
    /// 一行目の番地。
    #[save(3)]
    bits: u32,
    /// 行の間。
    #[save(4)]
    pitch: u32,
}

/// 呼んだ方法。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Step {
    /// GetLevelCount。
    #[save(1)]
    Counted,
    /// 段 0 の一度目の GetLevelDesc。
    #[save(2)]
    First,
    /// 段 0 の二度目の GetLevelDesc。
    #[save(3)]
    Second,
    /// 次の段の GetLevelDesc。
    #[save(4)]
    Described,
    /// GetSurfaceLevel。
    #[save(5)]
    Surfaced,
    /// 前の段の面の UnlockRect。
    #[save(6)]
    Unlocked {
        /// 次に書く面。
        #[save(1)]
        next: u32,
    },
    /// 前の段の面の Release。
    #[save(7)]
    Dropped {
        /// 次に書く面。
        #[save(1)]
        next: u32,
    },
    /// 面の GetDesc。
    #[save(8)]
    Desc,
    /// LockRect。
    #[save(9)]
    Locked,
    /// AddRef。
    #[save(10)]
    Held,
    /// ゲストの関数。
    #[save(11)]
    Called,
    /// 段の終わりの Release。
    #[save(12)]
    Filled,
    /// 最後の段の UnlockRect。
    #[save(13)]
    LastUnlocked,
    /// 最後の段の Release。
    #[save(14)]
    Done,
}

impl Job {
    /// 呼び出しの終わりに解くブロック。
    pub(super) const fn held(&self) -> Option<Va> {
        if self.colors == 0 { None } else { Some(Va::new(self.colors)) }
    }
}

/// D3DXFillTexture。
///
/// # 契約
/// - 拒む: テクスチャか関数が NULL なら D3DERR_INVALIDCALL。測っていない形式と大きさ、ロックできない面は `End`
/// - 後: 全ての画素を関数の返した色にして D3D_OK @test(sake::guests d3dxfill::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ゲストのヒープに置き場を取った後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, Va)) -> Result<Reply, End>)]
fn fill_texture(ctx: &mut Ctx<'_, '_, D3dx9>, (texture, function, data): (ComObject, Va, Va)) -> Result<Reply, End> {
    if texture.0 == 0 || function.get() == 0 {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let job = Job { texture: texture.0, function: function.get(), data: data.get(), step: Step::Counted, levels: 0, level: 0, colors: 0, surface: 0, target: Target::default(), at: Point::default() };
    invoke(ctx, texture.0, GET_LEVEL_COUNT, Vec::new(), job)
}

fn invoke(ctx: &mut Ctx<'_, '_, D3dx9>, object: u32, slot: u32, rest: Vec<Arg>, job: Job) -> Result<Reply, End> {
    leaf::call_method(ctx, ComObject(object), slot, rest, &Asked::Fill(job))
}

fn word(contents: &[Vec<u8>], at: usize) -> Result<u32, End> {
    contents.first().and_then(|block| block.as_chunks::<4>().0.get(at)).map(|bytes| u32::from_le_bytes(*bytes)).ok_or(state("テクスチャに渡した中身が戻っていない"))
}

fn level_desc(ctx: &mut Ctx<'_, '_, D3dx9>, step: Step, job: Job) -> Result<Reply, End> {
    let args = vec![Arg::Value(job.level), Arg::Block(vec![0; DESC_BYTES])];
    invoke(ctx, job.texture, GET_LEVEL_DESC, args, Job { step, ..job })
}

fn surface_level(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job) -> Result<Reply, End> {
    let args = vec![Arg::Value(job.level), Arg::Block(vec![0; 4])];
    invoke(ctx, job.texture, GET_SURFACE_LEVEL, args, Job { step: Step::Surfaced, ..job })
}

fn surface_desc(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job) -> Result<Reply, End> {
    invoke(ctx, job.surface, GET_DESC, vec![Arg::Block(vec![0; DESC_BYTES])], Job { step: Step::Desc, ..job })
}

/// `job` の待っていた呼び出しが `result` で戻った続き。
///
/// # 契約
/// - 拒む: 渡した中身が戻っていないか、方法の番地を読めなければ `End`
/// - 後: 次の呼び出しか、頼みの答え @test(sake::guests d3dxfill::the_default_host_matches_windows)
pub(super) fn returned(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
    let failed = result.cast_signed() < 0;
    match job.step {
        Step::Counted => level_desc(ctx, Step::First, Job { levels: result, ..job }),
        Step::First => level_desc(ctx, Step::Second, job),
        Step::Second => {
            let width = word(contents, 6)?;
            let length = fill::colors_length(width).filter(|_| job.levels != 0).ok_or(unsupported(NAME, D3dx9Case::UnmeasuredFill))?;
            // 最初の行の読む値は Windows ではヒープの残りで決まらないので、0 にする。
            let colors = ctx.heap_alloc_zeroed(length)?.ok_or(End::Limit(kome::Resource::BackingBytes))?;
            surface_level(ctx, Job { colors, ..job })
        }
        Step::Described => surface_level(ctx, job),
        Step::Surfaced => {
            if failed {
                return Err(unsupported(NAME, D3dx9Case::UnmeasuredFill));
            }
            let next = word(contents, 0)?;
            if job.level == 0 {
                surface_desc(ctx, Job { surface: next, ..job })
            } else {
                invoke(ctx, job.surface, UNLOCK_RECT, Vec::new(), Job { step: Step::Unlocked { next }, ..job })
            }
        }
        Step::Unlocked { next } => invoke(ctx, job.surface, RELEASE, Vec::new(), Job { step: Step::Dropped { next }, ..job }),
        Step::Dropped { next } => surface_desc(ctx, Job { surface: next, ..job }),
        Step::Desc => {
            let [format, width, height] = [word(contents, 0)?, word(contents, 6)?, word(contents, 7)?];
            if !MEASURED.contains(&format) {
                return Err(unsupported(NAME, D3dx9Case::UnmeasuredSurfaceFormat));
            }
            let room = ctx.heap_size(job.colors).ok_or(state("色の置き場が無い"))?;
            if height == 0 || fill::colors_length(width).is_none_or(|length| length > room) {
                return Err(unsupported(NAME, D3dx9Case::UnmeasuredFill));
            }
            let target = Target { format, size: Size { width, height }, bits: 0, pitch: 0 };
            let args = vec![Arg::Block(vec![0; 8]), Arg::Value(0), Arg::Value(NOSYSLOCK)];
            invoke(ctx, job.surface, LOCK_RECT, args, Job { step: Step::Locked, target, ..job })
        }
        Step::Locked => {
            if failed {
                return Err(unsupported(NAME, D3dx9Case::UnlockableSurface));
            }
            let target = Target { pitch: word(contents, 0)?, bits: word(contents, 1)?, ..job.target };
            invoke(ctx, job.surface, ADD_REF, Vec::new(), Job { step: Step::Held, target, ..job })
        }
        Step::Held => {
            // 実機は面をロックできると、最後のエラーに ERROR_MOD_NOT_FOUND を残す (guest/d3dxfill.golden)。
            ctx.set_last_error(WinError::MOD_NOT_FOUND)?;
            call(ctx, Job { at: Point::default(), ..job })
        }
        Step::Called => advance(ctx, job),
        Step::Filled => {
            let level = job.level.saturating_add(1);
            if level < job.levels {
                level_desc(ctx, Step::Described, Job { level, ..job })
            } else {
                invoke(ctx, job.surface, UNLOCK_RECT, Vec::new(), Job { step: Step::LastUnlocked, ..job })
            }
        }
        Step::LastUnlocked => invoke(ctx, job.surface, RELEASE, Vec::new(), Job { step: Step::Done, ..job }),
        Step::Done => Ok(Reply::Return(0)),
    }
}

/// いまの画素について関数を呼ぶ。
fn call(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job) -> Result<Reply, End> {
    let sample = fill::sample(job.at, job.target.size);
    let pair = |values: [f32; 2]| Arg::Block(values.iter().flat_map(|value| value.to_le_bytes()).collect());
    let out = Stride { base: job.colors, step: fill::VECTOR }.at(job.at.x);
    let args = vec![Arg::Value(out), pair(sample.coordinate), pair(sample.texel), Arg::Value(job.data)];
    let function = job.function;
    Ok(leaf::call(ctx, function, args, &Asked::Fill(Job { step: Step::Called, ..job })))
}

/// 関数が戻った。行の終わりなら面に書き、次の画素を呼ぶか段を終える。
fn advance(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job) -> Result<Reply, End> {
    let Size { width, height } = job.target.size;
    let x = job.at.x.saturating_add(1);
    if x < width {
        let at = Point { x, ..job.at };
        return call(ctx, Job { at, ..job });
    }
    let format = Format::from_code(job.target.format).ok_or(unsupported(NAME, D3dx9Case::UnmeasuredSurfaceFormat))?;
    let length = fill::colors_length(width).ok_or(state("幅が 0 の段"))?;
    let vectors = match ctx.read_vec_or_raise(Va::new(job.colors), host_len(length))? {
        Ok(vectors) => vectors,
        Err(raised) => return Ok(raised),
    };
    let row = Stride { base: job.target.bits, step: job.target.pitch }.at(job.at.y);
    if let Err(raised) = write_rows(ctx, &fill::row(format, job.at.y, &vectors), host_len(format.row_bytes(width)), (row, job.target.pitch))? {
        return Ok(raised);
    }
    let y = job.at.y.saturating_add(1);
    if y < height {
        return call(ctx, Job { at: Point { x: 0, y }, ..job });
    }
    invoke(ctx, job.surface, RELEASE, Vec::new(), Job { step: Step::Filled, ..job })
}
