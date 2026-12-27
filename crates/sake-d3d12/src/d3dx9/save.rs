//! D3DXSaveSurfaceToFileInMemory と D3DXSaveTextureToFileInMemory: 面かテクスチャの画素を画像ファイルにして ID3DXBuffer で返す。
//!
//! 呼ぶ順は Windows と同じ (guest/d3dxsave.golden)。面は GetDesc、読むだけの LockRect、AddRef、GetDesc、UnlockRect、Release。
//! テクスチャは GetType、段 0 の GetLevelDesc (DDS は GetLevelCount も) の後、書く段を順に取ってロックし、下の段から解いて、上の段から
//! もう一度 Release する。ファイルの作り方は [`sake_d3dx9_core::save`] にある。

use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{ComObject, Flags};
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::leaf;
use sake::win::state;
use sake_d3dx9_core::save::{self as rules, Container, Level, Source, Stored};
use sake_geom::{Rect, Size};
use sake_save::Save;

use super::{D3dx9, cases::D3dx9Case, needs, profile::Asked};

/// 実装している d3dx9 の関数。
pub static APIS: [Api; 2] = [api!(D3dx9, "D3DXSaveSurfaceToFileInMemory", save_surface), api!(D3dx9, "D3DXSaveTextureToFileInMemory", save_texture)];

const SURFACE_NAME: &str = "D3DXSaveSurfaceToFileInMemory";
const TEXTURE_NAME: &str = "D3DXSaveTextureToFileInMemory";
const INVALIDCALL: u32 = 0x8876_086C;
/// D3DLOCK_READONLY と D3DLOCK_NOSYSLOCK。
const READ_LOCK: u32 = 0x810;
/// 段の数の上限 (辺が 32768 まで)。
const LEVELS: usize = 16;
/// D3DXIMAGE_FILEFORMAT の最後の値 (PFM)。
const LAST_FILE_FORMAT: u32 = 8;
/// D3DRTYPE_TEXTURE。
const TEXTURE: u32 = 3;

const ADD_REF: u32 = 1;
const RELEASE: u32 = 2;
/// IDirect3DTexture9 の方法の番号。
const GET_TYPE: u32 = 10;
const GET_LEVEL_COUNT: u32 = 13;
const GET_LEVEL_DESC: u32 = 17;
const GET_SURFACE_LEVEL: u32 = 18;
/// IDirect3DSurface9 の方法の番号。
const GET_DESC: u32 = 12;
const LOCK_RECT: u32 = 13;
const UNLOCK_RECT: u32 = 14;

/// D3DSURFACE_DESC のバイト数。
const DESC_BYTES: usize = 8 * 4;

/// ロックした段。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Held {
    /// 面。
    #[save(1)]
    surface: u32,
    /// D3DFORMAT。
    #[save(2)]
    format: u32,
    /// 読む大きさ。
    #[save(3)]
    size: Size<u32>,
    /// 読み始める番地。
    #[save(4)]
    bits: u32,
    /// 行の間。
    #[save(5)]
    pitch: u32,
}

/// 呼び出しの続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Job {
    /// 面かテクスチャ。
    #[save(1)]
    object: u32,
    /// ID3DXBuffer を書く先。
    #[save(2)]
    out: Va,
    /// D3DXIMAGE_FILEFORMAT。
    #[save(3)]
    file: u32,
    /// 読む矩形の番地 (NULL は全体)。
    #[save(4)]
    rect: Va,
    /// 次に戻る所。
    #[save(5)]
    step: Step,
    /// 書く段の数。
    #[save(6)]
    levels: u32,
    /// 今の段。
    #[save(7)]
    level: u32,
    /// 取った段。
    #[save(8)]
    held: Vec<Held>,
    /// 呼び出しの答え。
    #[save(9)]
    answer: u32,
}

/// 呼んだ方法。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Step {
    /// テクスチャの GetType。
    #[save(1)]
    Kind,
    /// GetLevelDesc。
    #[save(2)]
    Described,
    /// GetLevelCount。
    #[save(3)]
    Counted,
    /// GetSurfaceLevel。
    #[save(4)]
    Surfaced,
    /// 面の一度目の GetDesc。
    #[save(5)]
    Desc,
    /// LockRect。
    #[save(6)]
    Locked,
    /// AddRef。
    #[save(7)]
    Referenced,
    /// 面の二度目の GetDesc。
    #[save(8)]
    Again,
    /// UnlockRect。
    #[save(9)]
    Unlocked,
    /// ロックに対する Release。
    #[save(10)]
    Released,
    /// GetSurfaceLevel に対する Release。
    #[save(11)]
    Dropped,
}

impl Job {
    const fn of_texture(&self) -> bool {
        self.levels != 0
    }

    const fn name(&self) -> &'static str {
        if self.of_texture() { TEXTURE_NAME } else { SURFACE_NAME }
    }
}

const fn start(object: ComObject, out: Va, file: u32, rect: Va, levels: u32, step: Step) -> Job {
    Job { object: object.0, out, file, rect, step, levels, level: 0, held: Vec::new(), answer: 0 }
}

/// D3DXSaveSurfaceToFileInMemory。
///
/// # 契約
/// - 拒む: 出力先か面が NULL なら D3DERR_INVALIDCALL。測っていないファイルと画素の形式、ロックできない面は `End`
/// - 後: 画像ファイルの ID3DXBuffer を書いて D3D_OK @test(sake::guests d3dxsave::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 面をロックした後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Flags, ComObject, Va, Va)) -> Result<Reply, End>)]
fn save_surface(ctx: &mut Ctx<'_, '_, D3dx9>, (out, Flags(file), surface, _palette, rect): (Va, Flags, ComObject, Va, Va)) -> Result<Reply, End> {
    if out.get() == 0 || surface.0 == 0 {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let mut job = start(surface, out, file, rect, 0, Step::Desc);
    job.held.push(Held { surface: surface.0, ..Held::default() });
    describe(ctx, job)
}

/// D3DXSaveTextureToFileInMemory。
///
/// # 契約
/// - 拒む: 出力先かテクスチャが NULL なら D3DERR_INVALIDCALL。平面でないテクスチャ、測っていないファイルと画素の形式は `End`
/// - 後: 画像ファイルの ID3DXBuffer を書いて D3D_OK @test(sake::guests d3dxsave::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 面をロックした後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Flags, ComObject, Va)) -> Result<Reply, End>)]
fn save_texture(ctx: &mut Ctx<'_, '_, D3dx9>, (out, Flags(file), texture, _palette): (Va, Flags, ComObject, Va)) -> Result<Reply, End> {
    if out.get() == 0 || texture.0 == 0 {
        return Ok(Reply::Return(INVALIDCALL));
    }
    if Container::of(file).is_none() {
        return Err(unsupported(TEXTURE_NAME, D3dx9Case::UnmeasuredFileFormat));
    }
    let job = start(texture, out, file, Va::new(0), 1, Step::Kind);
    invoke(ctx, texture.0, GET_TYPE, Vec::new(), job)
}

fn invoke(ctx: &mut Ctx<'_, '_, D3dx9>, object: u32, slot: u32, rest: Vec<Arg>, job: Job) -> Result<Reply, End> {
    leaf::call_method(ctx, ComObject(object), slot, rest, &Asked::Save(job))
}

fn word(contents: &[Vec<u8>], at: usize) -> Result<u32, End> {
    contents.first().and_then(|block| block.as_chunks::<4>().0.get(at)).map(|bytes| u32::from_le_bytes(*bytes)).ok_or(state("面に渡した中身が戻っていない"))
}

fn current(job: &mut Job) -> Result<&mut Held, End> {
    let level = host_len(job.level);
    job.held.get_mut(level).ok_or(state("取っていない段"))
}

fn describe(ctx: &mut Ctx<'_, '_, D3dx9>, mut job: Job) -> Result<Reply, End> {
    let surface = current(&mut job)?.surface;
    invoke(ctx, surface, GET_DESC, vec![Arg::Block(vec![0; DESC_BYTES])], job)
}

fn surface_level(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job) -> Result<Reply, End> {
    let args = vec![Arg::Value(job.level), Arg::Block(vec![0; 4])];
    invoke(ctx, job.object, GET_SURFACE_LEVEL, args, Job { step: Step::Surfaced, ..job })
}

fn unlock(ctx: &mut Ctx<'_, '_, D3dx9>, mut job: Job) -> Result<Reply, End> {
    let surface = current(&mut job)?.surface;
    invoke(ctx, surface, UNLOCK_RECT, Vec::new(), Job { step: Step::Unlocked, ..job })
}

/// `job` の待っていた呼び出しが `result` で戻った続き。
///
/// # 契約
/// - 拒む: 渡した中身が戻っていないか、方法の番地を読めなければ `End`
/// - 後: 次の呼び出しか、頼みの答え @test(sake::guests d3dxsave::the_default_host_matches_windows)
pub(super) fn returned(ctx: &mut Ctx<'_, '_, D3dx9>, mut job: Job, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
    let failed = result.cast_signed() < 0;
    let name = job.name();
    match job.step {
        Step::Kind => {
            if result != TEXTURE {
                return Err(unsupported(name, D3dx9Case::UnmeasuredSavedTexture));
            }
            let args = vec![Arg::Value(0), Arg::Block(vec![0; DESC_BYTES])];
            invoke(ctx, job.object, GET_LEVEL_DESC, args, Job { step: Step::Described, ..job })
        }
        Step::Described => {
            if Container::of(job.file) == Some(Container::Dds) {
                invoke(ctx, job.object, GET_LEVEL_COUNT, Vec::new(), Job { step: Step::Counted, ..job })
            } else {
                surface_level(ctx, job)
            }
        }
        Step::Counted => {
            if result == 0 || host_len(result) > LEVELS {
                return Err(unsupported(name, D3dx9Case::UnmeasuredSavedTexture));
            }
            surface_level(ctx, Job { levels: result, ..job })
        }
        Step::Surfaced => {
            if failed {
                return Err(unsupported(name, D3dx9Case::UnmeasuredSavedTexture));
            }
            job.held.push(Held { surface: word(contents, 0)?, ..Held::default() });
            describe(ctx, Job { step: Step::Desc, ..job })
        }
        Step::Desc => desc(ctx, job, contents),
        Step::Locked => {
            if failed {
                return Err(unsupported(name, D3dx9Case::UnlockableSurface));
            }
            let held = current(&mut job)?;
            held.pitch = word(contents, 0)?;
            held.bits = word(contents, 1)?;
            let surface = held.surface;
            invoke(ctx, surface, ADD_REF, Vec::new(), Job { step: Step::Referenced, ..job })
        }
        Step::Referenced => referenced(ctx, job),
        Step::Again => {
            let answer = write(ctx, &job)?;
            match answer {
                Ok(()) => unlock(ctx, job),
                Err(raised) => Ok(raised),
            }
        }
        Step::Unlocked => {
            let surface = current(&mut job)?.surface;
            invoke(ctx, surface, RELEASE, Vec::new(), Job { step: Step::Released, ..job })
        }
        Step::Released => match job.level.checked_sub(1) {
            Some(level) => unlock(ctx, Job { level, ..job }),
            None if job.of_texture() => drop_level(ctx, job),
            None => Ok(Reply::Return(job.answer)),
        },
        Step::Dropped => {
            let level = job.level.saturating_add(1);
            if level < job.levels { drop_level(ctx, Job { level, ..job }) } else { Ok(Reply::Return(job.answer)) }
        }
    }
}

fn drop_level(ctx: &mut Ctx<'_, '_, D3dx9>, mut job: Job) -> Result<Reply, End> {
    let surface = current(&mut job)?.surface;
    invoke(ctx, surface, RELEASE, Vec::new(), Job { step: Step::Dropped, ..job })
}

/// 面の一度目の GetDesc の後。矩形を確かめてロックする。
fn desc(ctx: &mut Ctx<'_, '_, D3dx9>, mut job: Job, contents: &[Vec<u8>]) -> Result<Reply, End> {
    let [format, width, height] = [word(contents, 0)?, word(contents, 6)?, word(contents, 7)?];
    let whole = Rect { left: 0, top: 0, right: width, bottom: height };
    let rect = if job.rect.get() == 0 {
        whole
    } else {
        match ctx.read_vec_or_raise(job.rect, 16)? {
            Ok(bytes) => {
                let mut sides = [0; 4];
                for (to, from) in sides.iter_mut().zip(bytes.as_chunks::<4>().0) {
                    *to = u32::from_le_bytes(*from);
                }
                let [left, top, right, bottom] = sides;
                Rect { left, top, right, bottom }
            }
            Err(raised) => return Ok(raised),
        }
    };
    if rect.left > rect.right || rect.top > rect.bottom || rect.right > width || rect.bottom > height {
        return Ok(Reply::Return(INVALIDCALL));
    }
    // 面の全体は、矩形を渡されていても NULL でロックする。
    let given = if rect == whole { Arg::Value(0) } else { Arg::Block([rect.left, rect.top, rect.right, rect.bottom].iter().flat_map(|side| side.to_le_bytes()).collect()) };
    let held = current(&mut job)?;
    held.format = format;
    held.size = sake_d3dx9_core::address::extent(rect);
    let surface = held.surface;
    let args = vec![Arg::Block(vec![0; 8]), given, Arg::Value(READ_LOCK)];
    invoke(ctx, surface, LOCK_RECT, args, Job { step: Step::Locked, ..job })
}

/// 段をロックして AddRef した後。
fn referenced(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job) -> Result<Reply, End> {
    // 実機は面をロックできると、最後のエラーに ERROR_MOD_NOT_FOUND を残す (guest/d3dxsave.golden)。
    ctx.set_last_error(WinError::MOD_NOT_FOUND)?;
    if !job.of_texture() {
        if job.file > LAST_FILE_FORMAT {
            return unlock(ctx, Job { answer: INVALIDCALL, ..job });
        }
        if Container::of(job.file).is_none() {
            return Err(unsupported(SURFACE_NAME, D3dx9Case::UnmeasuredFileFormat));
        }
        return describe(ctx, Job { step: Step::Again, ..job });
    }
    let level = job.level.saturating_add(1);
    if level < job.levels {
        return surface_level(ctx, Job { level, ..job });
    }
    match write(ctx, &job)? {
        Ok(()) => unlock(ctx, job),
        Err(raised) => Ok(raised),
    }
}

/// ロックしている段を読み、ファイルにして ID3DXBuffer を書く。
fn write(ctx: &mut Ctx<'_, '_, D3dx9>, job: &Job) -> Result<Result<(), Reply>, End> {
    let name = job.name();
    let held = job.held.as_slice();
    let format = held.first().map(|held| held.format).ok_or(state("取っていない段"))?;
    let source = Source::of(format).ok_or(unsupported(name, D3dx9Case::UnmeasuredSurfaceFormat))?;
    if matches!(source, Source::Blocks(_)) && job.rect.get() != 0 {
        return Err(unsupported(name, D3dx9Case::UnmeasuredRect));
    }
    let mut pixels = Vec::with_capacity(held.len());
    for level in held {
        let rows = source.rows(level.size, level.pitch);
        let length = if rows.height == 0 { 0 } else { rows.length().ok_or(unsupported(name, D3dx9Case::UnmeasuredRect))? };
        match ctx.read_vec_or_raise(Va::new(level.bits), host_len(length))? {
            Ok(bytes) => pixels.push((level.size, rules::packed(rows, &bytes))),
            Err(raised) => return Ok(Err(raised)),
        }
    }
    let levels: Vec<Level<'_>> = pixels.iter().map(|(size, rows)| Level { size: *size, rows }).collect();
    let file = match Container::of(job.file).ok_or(unsupported(name, D3dx9Case::UnmeasuredFileFormat))? {
        Container::Dds => {
            let stored = match source {
                Source::Plain(format) => Stored::Plain(format),
                Source::Blocks(codec) => Stored::Blocks(codec.code()),
            };
            rules::dds(stored, &levels)
        }
        flat @ (Container::Bmp | Container::Tga) => {
            let level = *levels.first().ok_or(state("取っていない段"))?;
            let unpacked;
            let (format, level) = match source {
                Source::Plain(format) => (format, level),
                Source::Blocks(codec) => {
                    unpacked = rules::unpacked(codec, level, needs::x87_control(ctx)?).ok_or(state("読む画素が足りない"))?;
                    (sake_d3dx9_core::load::Format::A8R8G8B8, Level { size: level.size, rows: &unpacked })
                }
            };
            if flat == Container::Tga { Some(rules::tga(format, level)) } else { rules::bmp(format, level) }
        }
    };
    needs::put_buffer(ctx, job.out, &file.ok_or(unsupported(name, D3dx9Case::UnmeasuredSurfaceFormat))?)
}
