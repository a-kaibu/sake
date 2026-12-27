//! D3DXLoadSurfaceFromMemory と、画像から読む D3DXLoadSurfaceFromFile{InMemory,A,W}・D3DXLoadSurfaceFromResource{A,W}。
//!
//! 面はゲストの書いたオブジェクトかもしれないので、Windows と同じ順に GetDesc、LockRect、AddRef、UnlockRect、Release を呼ぶ
//! (guest/d3dxload.golden)。一つ呼ぶごとに [`Job`] を続きに入れて待つ。画素の直し方は [`sake_d3dx9_core::load`] にある。
//!
//! 画像から読む版は、画像を読めるか確かめて情報を書き、読む矩形を画像の中で確かめてから面を呼ぶ (guest/d3dxloadfile.golden)。

use sake_geom::{Rect, Size};
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{Capacity, Color, ComObject, D3dFormat, DataLength, Flags, Hinstance};
use sake::win::error::WinError;
use sake_kernel32::folders::Chars;
use sake::win::leaf::Finished;
use sake::win::{Answered, Pending, Whole};
use kome::IoId;
use sake_d3dx9_core::address::{Rows, Stride, extent, signed_extent};
use sake_d3dx9_core::bitmap::{self, Bitmap, Part, Unread};
use sake_d3dx9_core::dxt::{self, Codec};
use sake_d3dx9_core::image::{self, Info};
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::leaf;
use sake::win::state;
use sake_d3dx9_core::load::{self as rules, Colors, Filter, Format, Image, Refused};
use sake_d3dx9_core::texture::FORMATS;
use sake_save::Save;

use super::file::{self, ResourceName};
use super::from_surface;
use super::image as reading;
use super::{D3dx9, cases::D3dx9Case, needs, profile::Asked, resource};

/// 実装している d3dx9 の関数。
pub static APIS: [Api; 6] = [
    api!(D3dx9, "D3DXLoadSurfaceFromFileA", from_file_a),
    api!(D3dx9, "D3DXLoadSurfaceFromFileInMemory", from_file_in_memory),
    api!(D3dx9, "D3DXLoadSurfaceFromFileW", from_file_w),
    api!(D3dx9, "D3DXLoadSurfaceFromMemory", load_surface_from_memory),
    api!(D3dx9, "D3DXLoadSurfaceFromResourceA", from_resource_a),
    api!(D3dx9, "D3DXLoadSurfaceFromResourceW", from_resource_w),
];

const NAME: &str = "D3DXLoadSurfaceFromMemory";
/// 画像から読む版の名前 (扱わない場合の知らせに使う)。
const PICTURE_NAME: &str = "D3DXLoadSurfaceFromFileInMemory";
/// D3DERR_INVALIDCALL。
const INVALIDCALL: u32 = 0x8876_086C;
/// D3DXERR_INVALIDDATA。
const INVALIDDATA: u32 = 0x8876_0B59;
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
    pub(super) surface: u32,
    /// 書く矩形の番地 (NULL は面の全体)。
    #[save(2)]
    pub(super) to: Va,
    /// 読む画素か画像の番地。
    #[save(3)]
    pub(super) memory: Va,
    /// 読む画素の形式。
    #[save(4)]
    pub(super) format: u32,
    /// 読む画素の行の間のバイト数。
    #[save(5)]
    pub(super) pitch: u32,
    /// 読む矩形 (左・上・右・下)。
    #[save(6)]
    pub(super) from: [u32; 4],
    /// フィルタ。
    #[save(7)]
    pub(super) filter: u32,
    /// 色抜きの色。
    #[save(8)]
    pub(super) key: u32,
    /// `memory` に在るもの。
    #[save(9, absent = Pixels::Memory)]
    pub(super) pixels: Pixels,
}

/// 読む元の番地に在るもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Pixels {
    /// 形式と行の間を呼び出し元の決めた画素。
    #[save(1)]
    Memory,
    /// 呼び出し元か資源の持つ画像。
    #[save(2)]
    Picture {
        /// バイト数。
        #[save(1)]
        size: u32,
    },
    /// ロックした面の画素。形式は面の形式。
    #[save(4)]
    Surface,
    /// ファイルを読んで置いた画像。呼び出しの終わりに解く。
    #[save(3)]
    Read {
        /// バイト数。
        #[save(1)]
        size: u32,
    },
}

/// 画像から読む版の、画像の置き場の他の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Wish {
    /// 書く面。
    #[save(1)]
    surface: u32,
    /// 書く矩形の番地。
    #[save(2)]
    to: Va,
    /// 読む矩形の番地 (NULL は画像の全体)。
    #[save(3)]
    from: Va,
    /// フィルタ。
    #[save(4)]
    filter: u32,
    /// 色抜きの色。
    #[save(5)]
    key: u32,
    /// D3DXIMAGE_INFO を書く番地 (NULL は書かない)。
    #[save(6)]
    info: Va,
}

/// 読んでいるファイルと、読み終えた中身。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Reading {
    /// 呼び出し元の頼み。
    #[save(1)]
    wish: Wish,
    /// 読み終えた中身。
    #[save(2)]
    bytes: Vec<u8>,
}

impl Job {
    /// 呼び出しの終わりに解くブロック。
    ///
    /// # 契約
    /// - 後: ファイルを読んで置いた画像の番地 @test(sake::guests d3dxloadfile::the_default_host_matches_windows)
    pub(super) const fn held(&self) -> Option<Va> {
        match self.request.pixels {
            Pixels::Read { .. } => Some(self.request.memory),
            Pixels::Memory | Pixels::Picture { .. } | Pixels::Surface => None,
        }
    }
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
    pub(super) pitch: u32,
    #[save(2)]
    pub(super) bits: u32,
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
    /// 読み込みの答えの行き先。
    #[save(3, absent = After::Answer)]
    after: After,
}

/// 読み込みの答えの行き先。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum After {
    /// 呼び出しの答え。
    #[save(1)]
    Answer,
    /// D3DXLoadSurfaceFromSurface が読む面を解く。
    #[save(2)]
    Surface(#[save(1)] from_surface::Tail),
}

impl After {
    fn done(self, ctx: &mut Ctx<'_, '_, D3dx9>, answer: u32) -> Result<Reply, End> {
        match self {
            After::Answer => Ok(Reply::Return(answer)),
            After::Surface(tail) => from_surface::loaded(ctx, tail, answer),
        }
    }
}

/// D3DXLoadSurfaceFromMemory。
///
/// # 契約
/// - 拒む: 読む矩形か面の方法の番地が読めなければ access violation
/// - 後: 面か画素か読む矩形が NULL なら何も呼ばず D3DERR_INVALIDCALL。他は面を聞いて書く @test(sake::guests d3dxload::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, Va, Va, D3dFormat, DataLength, Va, Va, Flags, Color)) -> Result<Reply, End>)]
fn load_surface_from_memory(ctx: &mut Ctx<'_, '_, D3dx9>, (surface, _palette, to, memory, format, pitch, _source_palette, from, filter, key): (ComObject, Va, Va, Va, D3dFormat, DataLength, Va, Va, Flags, Color)) -> Result<Reply, End> {
    if surface.0 == 0 || memory.get() == 0 || from.get() == 0 {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let from = match rect_at(ctx, from)? {
        Ok(rect) => rect,
        Err(raised) => return Ok(raised),
    };
    let request = Request { surface: surface.0, to, memory, format: format.0, pitch: pitch.0, from, filter: filter.0, key: key.0, pixels: Pixels::Memory };
    begin(ctx, request, After::Answer)
}

/// 面の形を聞くところから始める。
pub(super) fn begin(ctx: &mut Ctx<'_, '_, D3dx9>, request: Request, after: After) -> Result<Reply, End> {
    invoke(ctx, request.surface, GET_DESC, vec![Arg::Block(vec![0; DESC_BYTES])], Job { request, step: Step::Described, after })
}

/// 画像の中身を読んだもの。
struct Loaded {
    info: Info,
    picture: Bitmap,
}

/// `size` バイトの画像を番地 `data` から読む。読めなければ呼び出しの答え。
fn loaded(ctx: &mut Ctx<'_, '_, D3dx9>, data: Va, size: u32) -> Result<Result<Loaded, Reply>, End> {
    let bytes = match ctx.read_vec_or_raise(data, host_len(size))? {
        Ok(bytes) => bytes,
        Err(raised) => return Ok(Err(raised)),
    };
    let Some(info) = image::info(&bytes) else { return Ok(Err(Reply::Return(INVALIDDATA))) };
    match bitmap::decode_level(&bytes, info, 0) {
        Ok(picture) => Ok(Ok(Loaded { info: bitmap::loaded_info(info, &picture), picture })),
        Err(Unread::Broken) => Ok(Err(Reply::Return(INVALIDDATA))),
        Err(Unread::Unmeasured) => Err(unsupported(PICTURE_NAME, D3dx9Case::UnmeasuredImage)),
    }
}

/// 画像から面に読み込む。
///
/// # 契約
/// - 拒む: 読めないデータと矩形、書けない情報の出力先は access violation、扱わない画像なら `End`
/// - 後: 面かデータが NULL か大きさ 0 は D3DERR_INVALIDCALL、読めない画像は D3DXERR_INVALIDDATA。他は情報を書き、矩形が画像の外なら D3DERR_INVALIDCALL、そうでなければ面を呼ぶ @test(sake::guests d3dxloadfile::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 情報を書いた後で止まる
fn load_picture(ctx: &mut Ctx<'_, '_, D3dx9>, wish: Wish, data: Va, pixels: Pixels) -> Result<Reply, End> {
    let size = match pixels {
        Pixels::Picture { size } | Pixels::Read { size } => size,
        Pixels::Memory | Pixels::Surface => return Err(state("画素の読み込みに画像の版が来た")),
    };
    if wish.surface == 0 || data.get() == 0 || size == 0 {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let found = match loaded(ctx, data, size)? {
        Ok(found) => found,
        Err(reply) => return Ok(reply),
    };
    if wish.info.get() != 0 {
        let words: Vec<u8> = found.info.words().iter().flat_map(|word| word.to_le_bytes()).collect();
        if let Err(raised) = ctx.write_or_raise(wish.info, &words)? {
            return Ok(raised);
        }
    }
    let from = if wish.from.get() == 0 {
        [0, 0, found.info.width, found.info.height]
    } else {
        match rect_at(ctx, wish.from)? {
            Ok(rect) => rect,
            Err(raised) => return Ok(raised),
        }
    };
    let [left, top, right, bottom] = from;
    if left > right || top > bottom || right > found.info.width || bottom > found.info.height {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let request = Request { surface: wish.surface, to: wish.to, memory: data, format: 0, pitch: 0, from, filter: wish.filter, key: wish.key, pixels };
    begin(ctx, request, After::Answer)
}

/// D3DXLoadSurfaceFromFileInMemory。
///
/// # 契約
/// - 拒む: [`load_picture`] と同じ
/// - 後: [`load_picture`] @test(sake::guests d3dxloadfile::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, Va, Va, Capacity, Va, Flags, Color, Va)) -> Result<Reply, End>)]
fn from_file_in_memory(ctx: &mut Ctx<'_, '_, D3dx9>, (surface, _palette, to, data, size, from, filter, key, info): (ComObject, Va, Va, Va, Capacity, Va, Flags, Color, Va)) -> Result<Reply, End> {
    let wish = Wish { surface: surface.0, to, from, filter: filter.0, key: key.0, info };
    load_picture(ctx, wish, data, Pixels::Picture { size: size.get() })
}

/// D3DXLoadSurfaceFromFileA。
///
/// # 契約
/// - 拒む: [`from_path`] と同じ
/// - 後: [`from_path`] @test(sake::guests d3dxloadfile::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読み込みを出して止まる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, Va, Va, Va, Flags, Color, Va)) -> Result<Reply, End>)]
fn from_file_a(ctx: &mut Ctx<'_, '_, D3dx9>, (surface, _palette, to, path, from, filter, key, info): (ComObject, Va, Va, Va, Va, Flags, Color, Va)) -> Result<Reply, End> {
    from_path(ctx, (Chars::Ansi, path), Wish { surface: surface.0, to, from, filter: filter.0, key: key.0, info })
}

/// D3DXLoadSurfaceFromFileW。
///
/// # 契約
/// - 拒む: [`from_path`] と同じ
/// - 後: [`from_path`] @test(sake::guests d3dxloadfile::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読み込みを出して止まる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, Va, Va, Va, Flags, Color, Va)) -> Result<Reply, End>)]
fn from_file_w(ctx: &mut Ctx<'_, '_, D3dx9>, (surface, _palette, to, path, from, filter, key, info): (ComObject, Va, Va, Va, Va, Flags, Color, Va)) -> Result<Reply, End> {
    from_path(ctx, (Chars::Wide, path), Wish { surface: surface.0, to, from, filter: filter.0, key: key.0, info })
}

/// ファイルを開いて全部を読み、[`resumed`] で [`load_picture`] する。
fn from_path(ctx: &mut Ctx<'_, '_, D3dx9>, (chars, path): (Chars, Va), wish: Wish) -> Result<Reply, End> {
    if path.get() == 0 {
        return Ok(Reply::Return(INVALIDCALL));
    }
    match reading::open(ctx, PICTURE_NAME, chars, path)? {
        Ok((io, file)) => {
            ctx.dll_mut().surface_reads.insert(io, Reading { wish, bytes: Vec::new() });
            Ok(Reply::Block(Pending::Whole { io, file, reader: Whole::Leaf(sake::win::api::Dll::D3dx9), answer: None }))
        }
        Err(reply) => Ok(reply),
    }
}

/// D3DXLoadSurfaceFromResourceA。
///
/// # 契約
/// - 拒む: [`from_resource`] と同じ
/// - 後: [`from_resource`] @test(sake::guests d3dxloadfile::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 最後のエラーを書いて止まる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, Va, Hinstance, Va, Va, Flags, Color, Va)) -> Result<Reply, End>)]
fn from_resource_a(ctx: &mut Ctx<'_, '_, D3dx9>, (surface, _palette, to, module, name, from, filter, key, info): (ComObject, Va, Va, Hinstance, Va, Va, Flags, Color, Va)) -> Result<Reply, End> {
    from_resource(ctx, (Chars::Ansi, ResourceName { module: module.0, name }), Wish { surface: surface.0, to, from, filter: filter.0, key: key.0, info })
}

/// D3DXLoadSurfaceFromResourceW。
///
/// # 契約
/// - 拒む: [`from_resource`] と同じ
/// - 後: [`from_resource`] @test(sake::guests d3dxloadfile::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 最後のエラーを書いて止まる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, Va, Hinstance, Va, Va, Flags, Color, Va)) -> Result<Reply, End>)]
fn from_resource_w(ctx: &mut Ctx<'_, '_, D3dx9>, (surface, _palette, to, module, name, from, filter, key, info): (ComObject, Va, Va, Hinstance, Va, Va, Flags, Color, Va)) -> Result<Reply, End> {
    from_resource(ctx, (Chars::Wide, ResourceName { module: module.0, name }), Wish { surface: surface.0, to, from, filter: filter.0, key: key.0, info })
}

/// 資源を引いてから [`load_picture`]。面は引いた後で見る。
fn from_resource(ctx: &mut Ctx<'_, '_, D3dx9>, source: (Chars, ResourceName), wish: Wish) -> Result<Reply, End> {
    match resource::picture(ctx, PICTURE_NAME, source)? {
        Ok((data, size)) => load_picture(ctx, wish, data, Pixels::Picture { size }),
        Err(reply) => Ok(reply),
    }
}

/// ファイルを読み終えた。中身を覚える。答えは [`resumed`] が決める。
///
/// # 契約
/// - 拒む: [`reading::contents`] の拒むもの
/// - 後: 中身を覚える @test(sake::guests d3dxloadfile::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ファイルを閉じる前で止まる
pub(super) fn settled(ctx: &mut Ctx<'_, '_, D3dx9>, read: Finished<'_>) -> Result<Answered, End> {
    let io = read.io;
    let bytes = reading::contents(ctx, PICTURE_NAME, read)?.to_vec();
    ctx.dll_mut().surface_reads.get_mut(&io).ok_or(state("覚えていない画像のファイルの読み込み"))?.bytes = bytes;
    Ok(Answered { value: 0, error: WinError::SUCCESS })
}

/// 読み終えた後の続き。面の読み込みでなければ `None`。
///
/// # 契約
/// - 拒む: ヒープが尽きれば `End`
/// - 後: 中身をゲストのヒープに置いて [`load_picture`] @test(sake::guests d3dxloadfile::the_default_host_matches_windows)
pub(super) fn resumed(ctx: &mut Ctx<'_, '_, D3dx9>, io: IoId) -> Result<Option<Reply>, End> {
    let Some(Reading { wish, bytes }) = ctx.dll_mut().surface_reads.remove(&io) else { return Ok(None) };
    let size = u32::try_from(bytes.len()).map_err(|_| unsupported(PICTURE_NAME, D3dx9Case::UnreadableImage))?;
    let base = ctx.heap_alloc(size)?.ok_or(End::Limit(kome::Resource::BackingBytes))?;
    let data = Va::new(base);
    let reply = match ctx.write_or_raise(data, &bytes)? {
        Ok(()) => load_picture(ctx, wish, data, Pixels::Read { size })?,
        Err(raised) => raised,
    };
    file::released(ctx, Some(data), reply).map(Some)
}

/// 番地の RECT (左・上・右・下)。
pub(super) fn rect_at(ctx: &mut Ctx<'_, '_, D3dx9>, at: Va) -> Result<Result<[u32; 4], Reply>, End> {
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

pub(super) fn word(contents: &[Vec<u8>], block: usize, at: usize) -> Result<u32, End> {
    contents.get(block).and_then(|block| block.as_chunks::<4>().0.get(at)).map(|bytes| u32::from_le_bytes(*bytes)).ok_or(state("面に渡した中身が戻っていない"))
}

/// `job` の待っていた方法が `result` で戻った続き。
///
/// # 契約
/// - 拒む: 渡した中身が戻っていないか、方法の番地を読めなければ `End`
/// - 後: 次の方法の呼び出しか、頼みの答え @test(sake::guests d3dxload::the_default_host_matches_windows)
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
                return job.after.done(ctx, INVALIDCALL);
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
            // 実機は面をロックできると、最後のエラーに ERROR_MOD_NOT_FOUND を残す (guest/d3dxloadfile.golden)。
            ctx.set_last_error(WinError::MOD_NOT_FOUND)?;
            let answer = match store(ctx, job.request, target, locked)? {
                Ok(answer) => answer,
                Err(raised) => return Ok(raised),
            };
            invoke(ctx, surface, UNLOCK_RECT, Vec::new(), Job { step: Step::Unlocked { answer }, ..job })
        }
        Step::Unlocked { answer } => invoke(ctx, surface, RELEASE, Vec::new(), Job { step: Step::Released { answer }, ..job }),
        Step::Released { answer } => job.after.done(ctx, answer),
    }
}

/// ロックした面に画素を直して書く。答えは D3D_OK か、フィルタや形式を拒んだ値。
fn store(ctx: &mut Ctx<'_, '_, D3dx9>, request: Request, target: Target, locked: Locked) -> Result<Result<u32, Reply>, End> {
    let filter = match Filter::read(request.filter) {
        Ok(filter) => filter,
        Err(Refused::Invalid) => return Ok(Ok(INVALIDCALL)),
        Err(Refused::Unmeasured) => return Err(unsupported(NAME, D3dx9Case::UnmeasuredFilter)),
    };
    let size = extent(sides(target.rect));
    if let (Pixels::Surface, Some(codec)) = (request.pixels, Codec::from_code(target.format)) {
        return from_surface::store_blocks(ctx, request, (codec, filter), (size, target.rect), locked);
    }
    let made = match request.pixels {
        Pixels::Memory | Pixels::Surface => match from_memory_pixels(ctx, request, target.format, size, filter)? {
            Ok(made) => made,
            Err(answer) => return Ok(answer),
        },
        Pixels::Picture { size: bytes } | Pixels::Read { size: bytes } => match from_picture_pixels(ctx, request, bytes, target.format, size, filter)? {
            Ok(made) => made,
            Err(answer) => return Ok(answer),
        },
    };
    let format = Format::from_code(target.format).ok_or(unsupported(NAME, D3dx9Case::UnmeasuredSurfaceFormat))?;
    let line = host_len(format.row_bytes(size.width));
    // LockRect に矩形を渡したので、番地は矩形の左上を指す。
    Ok(write_rows(ctx, &made, line, (locked.bits, locked.pitch))?.map(|()| 0))
}

/// 直した画素か、書かずに終える呼び出しの答え。
pub(super) type Made = Result<Vec<u8>, Result<u32, Reply>>;

/// RECT の語の並び (左・上・右・下) の矩形。
pub(super) const fn sides([left, top, right, bottom]: [u32; 4]) -> Rect<u32> {
    Rect { left, top, right, bottom }
}

/// 呼び出し元の画素を、大きさ `size` の形式 `to` に直す。
fn from_memory_pixels(ctx: &mut Ctx<'_, '_, D3dx9>, request: Request, to: u32, size: Size<u32>, filter: Filter) -> Result<Made, End> {
    let known = |code: u32| FORMATS.contains(&code);
    if !known(request.format) || !known(to) {
        return Ok(Err(Ok(E_FAIL)));
    }
    if let (Pixels::Surface, Some(codec)) = (request.pixels, Codec::from_code(request.format)) {
        return from_surface::blocks_pixels(ctx, request, codec, to, size, filter);
    }
    let (Some(source), Some(format)) = (Format::from_code(request.format), Format::from_code(to)) else {
        return Err(unsupported(NAME, D3dx9Case::UnmeasuredSurfaceFormat));
    };
    let [left, top, ..] = request.from;
    let Some(Size { width, height }) = signed_extent(sides(request.from)) else {
        return Err(unsupported(NAME, D3dx9Case::UnmeasuredRect));
    };
    let bytes = if width == 0 || height == 0 {
        Vec::new()
    } else {
        let row = Stride { base: request.memory.get(), step: request.pitch }.at(top);
        let start = Stride { base: row, step: source.bytes() }.at(left);
        let length = Rows { pitch: request.pitch, line: source.row_bytes(width), height }.length().ok_or(unsupported(NAME, D3dx9Case::UnmeasuredRect))?;
        match ctx.read_vec_or_raise(Va::new(start), host_len(length))? {
            Ok(bytes) => bytes,
            Err(raised) => return Ok(Err(Err(raised))),
        }
    };
    let image = Image { format: source, width, height, pitch: request.pitch, bytes: &bytes };
    Ok(Ok(rules::load(image, format, size, filter, request.key).ok_or(state("読む画素が足りない"))?))
}

/// 画像の矩形の画素を、大きさ `size` の形式 `to` に直す。
fn from_picture_pixels(ctx: &mut Ctx<'_, '_, D3dx9>, request: Request, bytes: u32, to: u32, size: Size<u32>, filter: Filter) -> Result<Made, End> {
    if !FORMATS.contains(&to) {
        return Ok(Err(Ok(E_FAIL)));
    }
    let format = Format::from_code(to).ok_or(unsupported(NAME, D3dx9Case::UnmeasuredSurfaceFormat))?;
    let Loaded { info, picture } = match loaded(ctx, request.memory, bytes)? {
        Ok(found) => found,
        Err(reply) => return Ok(Err(Err(reply))),
    };
    let part = Part { from: sides(request.from), width: info.width };
    let made = if let Some(codec) = picture.blocks {
        let control = needs::x87_control(ctx)?;
        let whole = Size { width: info.width, height: info.height };
        let colors = dxt::decode(codec, &picture.bytes, whole, control).ok_or(state("読む画素が足りない"))?;
        let colors = part.cut(&colors, 1).ok_or(state("読む画素が足りない"))?;
        rules::load_colors(Colors { size: part.size(), colors: &colors }, format, size, filter, request.key)
    } else {
        let step = host_len(picture.format.bytes());
        let cut = part.cut(&picture.bytes, step).ok_or(state("読む画素が足りない"))?;
        let within = part.size();
        let image = Image { format: picture.format, width: within.width, height: within.height, pitch: picture.format.row_bytes(within.width), bytes: &cut };
        rules::load(image, format, size, filter, request.key)
    };
    Ok(Ok(made.ok_or(state("読む画素が足りない"))?))
}

/// `made` の行 (一行 `line` バイト) を、行の間が `pitch` の番地 `bits` から書く。
pub(super) fn write_rows(ctx: &mut Ctx<'_, '_, D3dx9>, made: &[u8], line: usize, (bits, pitch): (u32, u32)) -> Result<Result<(), Reply>, End> {
    if line == 0 {
        return Ok(Ok(()));
    }
    for (row, pixels) in (0u32..).zip(made.chunks_exact(line)) {
        let at = Stride { base: bits, step: pitch }.at(row);
        if let Err(raised) = ctx.write_or_raise(Va::new(at), pixels)? {
            return Ok(Err(raised));
        }
    }
    Ok(Ok(()))
}
