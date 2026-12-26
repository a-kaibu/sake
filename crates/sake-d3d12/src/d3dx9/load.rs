//! D3DXLoadSurfaceFromMemory。
//!
//! 面はゲストの書いたオブジェクトかもしれないので、Windows と同じ順に GetDesc、LockRect、AddRef、UnlockRect、Release を呼ぶ
//! (guest/d3dxload.golden)。一つ呼ぶごとに [`Job`] を続きに入れて待つ。画素の直し方は [`sake_d3dx9_core::load`] にある。

use sake_geom::Size;
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{Color, ComObject, D3dFormat, DataLength, Flags};
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::leaf;
use sake::win::state;
use sake_d3dx9_core::load::{self as rules, Filter, Format, Image, Refused};
use sake_d3dx9_core::texture::FORMATS;
use sake_save::Save;

use super::{D3dx9, cases::D3dx9Case, profile::Asked};

/// 実装している d3dx9 の関数。
pub static APIS: [Api; 1] = [api!(D3dx9, "D3DXLoadSurfaceFromMemory", load_surface_from_memory)];

const NAME: &str = "D3DXLoadSurfaceFromMemory";
/// D3DERR_INVALIDCALL。
const INVALIDCALL: u32 = 0x8876_086C;
/// E_FAIL。知らない形式の画素。
const E_FAIL: u32 = 0x8000_4005;
/// D3DLOCK_NOSYSLOCK。
const NOSYSLOCK: u32 = 0x800;
/// IUnknown の表の AddRef の欄。
const ADD_REF: u32 = 1;
/// IUnknown の表の Release の欄。
const RELEASE: u32 = 2;
/// IDirect3DSurface9 の表の GetDesc の欄。
const GET_DESC: u32 = 12;
/// IDirect3DSurface9 の表の LockRect の欄。
const LOCK_RECT: u32 = 13;
/// IDirect3DSurface9 の表の UnlockRect の欄。
const UNLOCK_RECT: u32 = 14;
/// D3DSURFACE_DESC のバイト数。
const DESC_BYTES: usize = 32;

/// 呼び出し元の頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Request {
    /// 書く面。
    #[save(1)]
    surface: u32,
    /// 書く矩形の番地 (NULL は面の全体)。
    #[save(2)]
    to: Va,
    /// 読む画素の番地。
    #[save(3)]
    memory: Va,
    /// 読む画素の形式。
    #[save(4)]
    format: u32,
    /// 読む画素の行の間のバイト数。
    #[save(5)]
    pitch: u32,
    /// 読む矩形 (左・上・右・下)。
    #[save(6)]
    from: [u32; 4],
    /// フィルタ。
    #[save(7)]
    filter: u32,
    /// 色抜きの色。
    #[save(8)]
    key: u32,
}

/// 面の形と、書く矩形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Target {
    /// 面の形式。
    #[save(1)]
    format: u32,
    /// 書く矩形 (左・上・右・下)。
    #[save(2)]
    rect: [u32; 4],
}

/// ロックした面の行の間のバイト数と先頭の番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Locked {
    #[save(1)]
    pitch: u32,
    #[save(2)]
    bits: u32,
}

/// 呼んで戻りを待っている方法。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Step {
    /// GetDesc。
    #[save(1)]
    Described,
    /// LockRect。
    #[save(2)]
    Locked {
        /// 書く先。
        #[save(1)]
        target: Target,
    },
    /// AddRef。
    #[save(3)]
    Held {
        /// 書く先。
        #[save(1)]
        target: Target,
        /// ロックした所。
        #[save(2)]
        locked: Locked,
    },
    /// UnlockRect。
    #[save(4)]
    Unlocked {
        /// 頼みの答え。
        #[save(1)]
        answer: u32,
    },
    /// Release。
    #[save(5)]
    Released {
        /// 頼みの答え。
        #[save(1)]
        answer: u32,
    },
}

/// 方法を呼んで待つ間の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Job {
    /// 呼び出し元の頼み。
    #[save(1)]
    request: Request,
    /// 待っている方法。
    #[save(2)]
    step: Step,
}

/// D3DXLoadSurfaceFromMemory。
///
/// # 契約
/// - 拒む: 読む矩形か面の方法の番地が読めなければ access violation
/// - 後: 面か画素か読む矩形が NULL なら何も呼ばず D3DERR_INVALIDCALL。他は面を聞いて書く @test(sake::guests d3dxload::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, Va, Va, D3dFormat, DataLength, Va, Va, Flags, Color)) -> Result<Reply, End>)]
fn load_surface_from_memory(ctx: &mut Ctx<'_, '_, D3dx9>, (surface, _palette, to, memory, format, pitch, _source_palette, from, filter, key): (ComObject, Va, Va, Va, D3dFormat, DataLength, Va, Va, Flags, Color)) -> Result<Reply, End> {
    if surface.0 == 0 || memory.get() == 0 || from.get() == 0 {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let from = match rect_at(ctx, from)? {
        Ok(rect) => rect,
        Err(raised) => return Ok(raised),
    };
    let request = Request { surface: surface.0, to, memory, format: format.0, pitch: pitch.0, from, filter: filter.0, key: key.0 };
    invoke(ctx, surface.0, GET_DESC, vec![Arg::Block(vec![0; DESC_BYTES])], Job { request, step: Step::Described })
}

/// 番地の RECT (左・上・右・下)。
fn rect_at(ctx: &mut Ctx<'_, '_, D3dx9>, at: Va) -> Result<Result<[u32; 4], Reply>, End> {
    let bytes = match ctx.read_vec_or_raise(at, 16)? {
        Ok(bytes) => bytes,
        Err(raised) => return Ok(Err(raised)),
    };
    let mut rect = [0; 4];
    for (to, from) in rect.iter_mut().zip(bytes.as_chunks::<4>().0) {
        *to = u32::from_le_bytes(*from);
    }
    Ok(Ok(rect))
}

fn invoke(ctx: &mut Ctx<'_, '_, D3dx9>, object: u32, slot: u32, rest: Vec<Arg>, job: Job) -> Result<Reply, End> {
    leaf::call_method(ctx, ComObject(object), slot, rest, &Asked::Load(job))
}

fn word(contents: &[Vec<u8>], block: usize, at: usize) -> Result<u32, End> {
    contents.get(block).and_then(|block| block.as_chunks::<4>().0.get(at)).map(|bytes| u32::from_le_bytes(*bytes)).ok_or(state("面に渡した中身が戻っていない"))
}

/// `job` の待っていた方法が `result` で戻った続き。
///
/// # 契約
/// - 拒む: 渡した中身が戻っていないか、方法の番地を読めなければ `End`
/// - 後: 次の方法の呼び出しか、頼みの答え @test(sake::guests d3dxload::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 画素を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
pub(super) fn returned(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
    let succeeded = result.cast_signed() >= 0;
    let surface = job.request.surface;
    match job.step {
        Step::Described => {
            // GetDesc の失敗は見ない (渡した中身は 0 のまま)。
            let [format, width, height] = [word(contents, 0, 0)?, word(contents, 0, 6)?, word(contents, 0, 7)?];
            let rect = if job.request.to.get() == 0 {
                [0, 0, width, height]
            } else {
                match rect_at(ctx, job.request.to)? {
                    Ok(rect) => rect,
                    Err(raised) => return Ok(raised),
                }
            };
            let [left, top, right, bottom] = rect;
            if left > right || top > bottom || right > width || bottom > height {
                return Ok(Reply::Return(INVALIDCALL));
            }
            // 面の全体を書くときは、矩形を渡されていても NULL でロックする。
            let given = if rect == [0, 0, width, height] { Arg::Value(0) } else { Arg::Block(rect.iter().flat_map(|side| side.to_le_bytes()).collect()) };
            let args = vec![Arg::Block(vec![0; 8]), given, Arg::Value(NOSYSLOCK)];
            invoke(ctx, surface, LOCK_RECT, args, Job { step: Step::Locked { target: Target { format, rect } }, ..job })
        }
        Step::Locked { target } => {
            if !succeeded {
                // 実機は一時の面を作って写し直す。
                return Err(unsupported(NAME, D3dx9Case::UnlockableSurface));
            }
            let locked = Locked { pitch: word(contents, 0, 0)?, bits: word(contents, 0, 1)? };
            invoke(ctx, surface, ADD_REF, Vec::new(), Job { step: Step::Held { target, locked }, ..job })
        }
        Step::Held { target, locked } => {
            let answer = match store(ctx, job.request, target, locked)? {
                Ok(answer) => answer,
                Err(raised) => return Ok(raised),
            };
            invoke(ctx, surface, UNLOCK_RECT, Vec::new(), Job { step: Step::Unlocked { answer }, ..job })
        }
        Step::Unlocked { answer } => invoke(ctx, surface, RELEASE, Vec::new(), Job { step: Step::Released { answer }, ..job }),
        Step::Released { answer } => Ok(Reply::Return(answer)),
    }
}

/// ロックした面に画素を直して書く。答えは D3D_OK か、フィルタや形式を拒んだ値。
fn store(ctx: &mut Ctx<'_, '_, D3dx9>, request: Request, target: Target, locked: Locked) -> Result<Result<u32, Reply>, End> {
    let filter = match Filter::read(request.filter) {
        Ok(filter) => filter,
        Err(Refused::Invalid) => return Ok(Ok(INVALIDCALL)),
        Err(Refused::Unmeasured) => return Err(unsupported(NAME, D3dx9Case::UnmeasuredFilter)),
    };
    let known = |code: u32| FORMATS.contains(&code);
    if !known(request.format) || !known(target.format) {
        return Ok(Ok(E_FAIL));
    }
    let (Some(source), Some(format)) = (Format::from_code(request.format), Format::from_code(target.format)) else {
        return Err(unsupported(NAME, D3dx9Case::UnmeasuredSurfaceFormat));
    };
    let [left, top, right, bottom] = request.from;
    let [width, height] = [right.cast_signed().saturating_sub(left.cast_signed()), bottom.cast_signed().saturating_sub(top.cast_signed())];
    let (Ok(width), Ok(height)) = (u32::try_from(width), u32::try_from(height)) else {
        return Err(unsupported(NAME, D3dx9Case::UnmeasuredRect));
    };
    let bytes = if width == 0 || height == 0 {
        Vec::new()
    } else {
        let start = request.memory.get().wrapping_add(top.wrapping_mul(request.pitch)).wrapping_add(left.wrapping_mul(source.bytes()));
        let length = u64::from(height.saturating_sub(1)).saturating_mul(u64::from(request.pitch)).saturating_add(u64::from(width).saturating_mul(u64::from(source.bytes())));
        let length = u32::try_from(length).map_err(|_| unsupported(NAME, D3dx9Case::UnmeasuredRect))?;
        match ctx.read_vec_or_raise(Va::new(start), host_len(length))? {
            Ok(bytes) => bytes,
            Err(raised) => return Ok(Err(raised)),
        }
    };
    let [to_left, to_top, to_right, to_bottom] = target.rect;
    let size = Size { width: to_right.saturating_sub(to_left), height: to_bottom.saturating_sub(to_top) };
    let image = Image { format: source, width, height, pitch: request.pitch, bytes: &bytes };
    let made = rules::load(image, format, size, filter, request.key).ok_or(state("読む画素が足りない"))?;
    let across = size.width;
    let line = host_len(across.saturating_mul(format.bytes()));
    // LockRect に矩形を渡したので、番地は矩形の左上を指す。
    Ok(write_rows(ctx, &made, line, (locked.bits, locked.pitch))?.map(|()| 0))
}

/// `made` の行 (一行 `line` バイト) を、行の間が `pitch` の番地 `bits` から書く。
pub(super) fn write_rows(ctx: &mut Ctx<'_, '_, D3dx9>, made: &[u8], line: usize, (bits, pitch): (u32, u32)) -> Result<Result<(), Reply>, End> {
    if line == 0 {
        return Ok(Ok(()));
    }
    for (row, pixels) in (0u32..).zip(made.chunks_exact(line)) {
        let at = bits.wrapping_add(row.wrapping_mul(pitch));
        if let Err(raised) = ctx.write_or_raise(Va::new(at), pixels)? {
            return Ok(Err(raised));
        }
    }
    Ok(Ok(()))
}
