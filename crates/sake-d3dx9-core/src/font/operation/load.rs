//! 字を一つずつテクスチャに読み込む。GetGlyphData と Preload の四つの関数が使う。

use sake_save::Save;
use sake_winapi::guest::Va;
use sake_winapi::step::{Halt, Step};

use super::{Answered, FontCase, draw, Next, Request, Screen, Stepped, done};
use crate::font::joined::{Joining, Run};
use crate::font::atlas::{self, BLANK, EDGE, Raster};
use crate::font::glyph::{self, Line, Placed};
use crate::sprite::operation::{Given, Method};

mod joined;

/// IUnknown の AddRef の欄。
const ADD_REF: u32 = 1;
/// IDirect3DDevice9 の表の CreateTexture の欄。
const CREATE_TEXTURE: u32 = 23;
/// IDirect3DTexture9 の表の LockRect の欄。
const LOCK_RECT: u32 = 19;
/// IDirect3DTexture9 の表の UnlockRect の欄。
const UNLOCK_RECT: u32 = 20;
/// D3DFMT_A8R8G8B8。
const A8R8G8B8: u32 = 21;
/// D3DPOOL_MANAGED。
const MANAGED: u32 = 1;

/// 読み込んだ後にすること。
#[derive(Clone, Debug, Default, Save)]
pub enum Finish {
    /// S_OK を答える。
    #[default]
    Preloaded,
    /// GetGlyphData の答えを書く。
    Data {
        /// 字の番号。
        glyph: u16,
        /// テクスチャ、黒い箱、送りの書き戻し先。
        out: [u32; 3],
    },
    /// DrawText の字を並べて描く。
    Text(Box<draw::Drawing>),
}

/// 読み込むもの。
#[derive(Clone, Debug, Save)]
pub enum Item {
    /// 字を一つずつ置くテクスチャの字。
    Glyph(u16),
    /// 一度に描く並び。
    Run(Run),
}

impl Default for Item {
    fn default() -> Self {
        Item::Glyph(0)
    }
}

/// テクスチャを待っている書き込み。
#[derive(Clone, Debug, Save)]
pub enum Pending {
    /// 一字。
    Glyph {
        /// 字。
        glyph: u16,
        /// 画素。
        raster: Raster,
    },
    /// 一度に描いた並びの次の升。
    Cell(Box<Joining>),
}

impl Default for Pending {
    fn default() -> Self {
        Pending::Glyph { glyph: 0, raster: Raster::default() }
    }
}

/// 読み込む仕事。
#[derive(Clone, Debug, Default, Save)]
pub struct Job {
    /// フォント。
    pub this: u32,
    /// 残りの読み込むもの (後ろから読み込む)。
    pub rest: Vec<Item>,
    /// 終わりにすること。
    pub finish: Finish,
}

/// 呼び出し一つ分の状態。
#[derive(Clone, Debug, Default, Save)]
pub enum Stage {
    /// 字の番号を引いた。
    #[default]
    Indexed,
    /// 字の画素を作った。
    Rastered {
        /// 字。
        glyph: u16,
    },
    /// 一度に描く並びの字の画素を作った。
    Joining(Box<Joining>),
    /// CreateTexture した。
    Created(Pending),
    /// 新しいテクスチャを全て塗るためにロックした。
    Clearing {
        /// テクスチャ。
        texture: u32,
        /// 塗った後の書き込み。
        then: Pending,
    },
    /// 塗り終えてロックを解いた。
    Cleared(Pending),
    /// 字を書くためにロックした。
    Writing {
        /// テクスチャ。
        texture: u32,
        /// 書く画素。
        texels: Vec<([u32; 2], u32)>,
        /// 一度に描いた並びの残り。
        rest: Option<Box<Joining>>,
    },
    /// 字を書いてロックを解いた。
    Written(Option<Box<Joining>>),
    /// GetGlyphData のテクスチャの AddRef をした。
    Referenced,
}

const fn ask(request: Request, job: Job, stage: Stage) -> Stepped {
    Ok(Step::Ask(request, Next::Loading { job, stage }))
}

const fn method(object: u32, slot: u32, args: Vec<Given>) -> Request {
    Request::Call(Method { object, slot, args, frees: None })
}

/// 段 0 の全体のロック。D3DLOCKED_RECT を書き戻し先に受ける。
fn lock(texture: u32) -> Request {
    method(texture, LOCK_RECT, vec![Given::Value(0), Given::Block(vec![0; 8]), Given::Value(0), Given::Value(0)])
}

fn unlock(texture: u32) -> Request {
    method(texture, UNLOCK_RECT, vec![Given::Value(0)])
}

/// ロックの答えのピッチと画素の番地。
fn locked(reply: &Answered) -> Result<[u32; 2], Halt> {
    let words = reply.contents.first().map(|block| block.as_chunks::<4>().0).ok_or(Halt::Refused(FontCase::NoTexture.into()))?;
    match words {
        [pitch, bits, ..] if reply.result.cast_signed() >= 0 => Ok([u32::from_le_bytes(*pitch), u32::from_le_bytes(*bits)]),
        _ => Err(Halt::Refused(FontCase::NoTexture.into())),
    }
}

/// テクスチャの画素の番地。
const fn texel([pitch, bits]: [u32; 2], [x, y]: [u32; 2]) -> Va {
    Va::new(bits).wrapping_add(y.wrapping_mul(pitch).wrapping_add(x.wrapping_mul(4)))
}

/// 次の読み込んでいない字の画素を頼むか、終える。
pub(super) fn advance(screen: &mut Screen<'_>, mut job: Job) -> Stepped {
    let font = screen.font(job.this)?;
    while let Some(item) = job.rest.pop() {
        match item {
            Item::Glyph(glyph) if !font.atlas.loaded.contains_key(&glyph) => {
                let request = Request::Raster { held: font.held(), glyph };
                return ask(request, job, Stage::Rastered { glyph });
            }
            Item::Run(run) if !font.atlas.joined.runs.contains_key(&run.glyphs) => {
                return joined::next(screen, job, Box::new(Joining { run, ..Joining::default() }));
            }
            Item::Glyph(_) | Item::Run(_) => {}
        }
    }
    finish(screen, job)
}

/// 読み込み終えた。
fn finish(screen: &mut Screen<'_>, job: Job) -> Stepped {
    let (glyph, out) = match job.finish {
        Finish::Preloaded => return done(0),
        Finish::Data { glyph, out } => (glyph, out),
        Finish::Text(drawing) => return draw::lay_out(screen, *drawing),
    };
    let found = screen.font(job.this)?.atlas.loaded.get(&glyph).copied().ok_or(Halt::Refused(FontCase::NoTexture.into()))?;
    let [texture_out, box_out, cell_out] = out;
    if texture_out != 0 {
        screen.guest.write(Va::new(texture_out), &found.texture.to_le_bytes())?;
    }
    if box_out != 0 {
        let bytes: Vec<u8> = found.area.into_iter().flat_map(i32::to_le_bytes).collect();
        screen.guest.write(Va::new(box_out), &bytes)?;
    }
    if cell_out != 0 {
        let bytes: Vec<u8> = found.cell.into_iter().flat_map(i32::to_le_bytes).collect();
        screen.guest.write(Va::new(cell_out), &bytes)?;
    }
    if found.texture == 0 || texture_out == 0 {
        return done(0);
    }
    ask(method(found.texture, ADD_REF, Vec::new()), Job { finish: Finish::Preloaded, ..job }, Stage::Referenced)
}

/// 字を升目に置いて、書くためにロックする。
fn put(screen: &mut Screen<'_>, job: Job, pending: Pending) -> Stepped {
    match pending {
        Pending::Glyph { glyph, raster } => {
            let atlas = &mut screen.font(job.this)?.atlas;
            let placed: Option<(u32, Placed)> = atlas.place(glyph, &raster);
            let (texture, texels) = match placed {
                Some((texture, placed)) => (texture, atlas::texels(&raster, placed)),
                None => (atlas.texture, Vec::new()),
            };
            ask(lock(texture), job, Stage::Writing { texture, texels, rest: None })
        }
        Pending::Cell(joining) => joined::put(screen, job, joining),
    }
}

/// テクスチャを作る。
fn create(screen: &mut Screen<'_>, job: Job, pending: Pending) -> Stepped {
    let args = [EDGE, EDGE, 1, 0, A8R8G8B8, MANAGED].map(Given::Value).into_iter().chain([Given::Block(vec![0; 4]), Given::Value(0)]).collect();
    let device = screen.font(job.this)?.device;
    ask(method(device, CREATE_TEXTURE, args), job, Stage::Created(pending))
}

/// 升目に置ける大きさの字か。
fn fits(side: u32) -> Result<(), Halt> {
    if atlas::capacity(side) == 0 {
        return Err(Halt::Refused(FontCase::LargeGlyph.into()));
    }
    Ok(())
}

/// 画素を受けた後。テクスチャが足りなければ作る。
fn rastered(screen: &mut Screen<'_>, job: Job, glyph: u16, raster: Raster) -> Stepped {
    let [height, ascent] = raster.line;
    if raster.inked() {
        fits(glyph::side(Line { height, ascent }))?;
    }
    let pending = Pending::Glyph { glyph, raster };
    let full = match &pending {
        Pending::Glyph { raster, .. } => screen.font(job.this)?.atlas.full(raster),
        Pending::Cell(_) => false,
    };
    if full { create(screen, job, pending) } else { put(screen, job, pending) }
}

/// 読み込みの呼び出しが戻った後。
///
/// # Errors
///
/// ゲストのメモリに書けないか、テクスチャを作れないかロックできない。
pub(super) fn resume(screen: &mut Screen<'_>, job: Job, stage: Stage, reply: &Answered) -> Stepped {
    match stage {
        Stage::Indexed => {
            let glyphs = reply.contents.first().ok_or(Halt::Refused(FontCase::NoGlyph.into()))?;
            let rest = glyphs.as_chunks::<2>().0.iter().rev().map(|pair| Item::Glyph(u16::from_le_bytes(*pair))).collect();
            advance(screen, Job { rest, ..job })
        }
        Stage::Rastered { glyph } => {
            let raster = reply.raster.clone().ok_or(Halt::Refused(FontCase::NoGlyph.into()))?;
            rastered(screen, job, glyph, raster)
        }
        Stage::Joining(joining) => {
            let raster = reply.raster.as_ref().ok_or(Halt::Refused(FontCase::NoGlyph.into()))?;
            joined::drawn(screen, job, joining, raster)
        }
        Stage::Created(pending) => {
            let texture = reply.contents.last().and_then(|block| block.first_chunk::<4>()).map(|bytes| u32::from_le_bytes(*bytes));
            let texture = texture.filter(|texture| reply.result.cast_signed() >= 0 && *texture != 0).ok_or(Halt::Refused(FontCase::NoTexture.into()))?;
            let atlas = &mut screen.font(job.this)?.atlas;
            match &pending {
                Pending::Glyph { .. } => atlas.grow(texture),
                Pending::Cell(_) => atlas.grow_joined(texture),
            }
            ask(lock(texture), job, Stage::Clearing { texture, then: pending })
        }
        Stage::Clearing { texture, then } => {
            let at = locked(reply)?;
            let row: Vec<u8> = (0..EDGE).flat_map(|_| BLANK.to_le_bytes()).collect();
            for y in 0..EDGE {
                screen.guest.write(texel(at, [0, y]), &row)?;
            }
            ask(unlock(texture), job, Stage::Cleared(then))
        }
        Stage::Cleared(pending) => put(screen, job, pending),
        Stage::Writing { texture, texels, rest } => {
            let at = locked(reply)?;
            for (place, value) in texels {
                screen.guest.write(texel(at, place), &value.to_le_bytes())?;
            }
            ask(unlock(texture), job, Stage::Written(rest))
        }
        Stage::Written(None) => advance(screen, job),
        Stage::Written(Some(joining)) => joined::cell(screen, job, joining),
        Stage::Referenced => done(0),
    }
}
