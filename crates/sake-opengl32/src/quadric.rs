//! glu32 の立体 (球・円柱・円盤)。設定は Windows と同じくゲストのヒープの GLUquadric に置き、呼び出しは opengl32 の関数と同じ道で出す。

use sake_gl::command::Command;
use sake_gl::glu::quadric::{Cylinder, Disk, DrawStyle, Fault, Normals, Orientation, Quadric, Shape, Sink, Sphere, Stroke, draw};
use sake_gl::order::Order;

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{GlEnum, GlInt};
use sake::win::callback::{Arg, Callback, Then as Resume};
use sake::win::ctx::{Ctx, Then};

use super::Opengl32;
use super::cases::Opengl32Case;
use super::orders::submit;

/// 立体の関数。
pub static APIS: [Api; 11] = [
    api!(Glu32, "gluCylinder", cylinder),
    api!(Glu32, "gluDeleteQuadric", delete),
    api!(Glu32, "gluDisk", disk),
    api!(Glu32, "gluNewQuadric", new),
    api!(Glu32, "gluPartialDisk", partial_disk),
    api!(Glu32, "gluQuadricCallback", set_callback),
    api!(Glu32, "gluQuadricDrawStyle", set_style),
    api!(Glu32, "gluQuadricNormals", set_normals),
    api!(Glu32, "gluQuadricOrientation", set_orientation),
    api!(Glu32, "gluQuadricTexture", set_texture),
    api!(Glu32, "gluSphere", sphere),
];

/// GLU_ERROR (gluQuadricCallback の種類)。
const ON_ERROR: u32 = 100_103;
/// GLU_INVALID_ENUM。
const INVALID_ENUM: u32 = 100_900;
/// GLU_INVALID_VALUE。
const INVALID_VALUE: u32 = 100_901;

/// ゲストの GLUquadric の語の並び。
#[derive(Clone, Copy)]
struct Kept {
    /// 設定。
    quadric: Quadric,
    /// 誤りを知らせる関数。0 なら知らせない。
    on_error: u32,
}

impl Kept {
    /// 語の並びを読む。
    ///
    /// # 契約
    /// - 拒む: 知らない番号を持つ並びは `None` @test(sake::guests gluquad::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ゲストのメモリのどの値でも
    fn read([normals, textured, orientation, style, on_error]: [u32; 5]) -> Option<Kept> {
        let quadric = Quadric { normals: Normals::from_number(normals)?, textured: textured != 0, orientation: Orientation::from_number(orientation)?, style: DrawStyle::from_number(style)? };
        Some(Kept { quadric, on_error })
    }

    /// 語の並びの中身。
    ///
    /// # 契約
    /// - 後: [`Kept::read`] で読み戻せるバイトの並び @test(sake::guests gluquad::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: どの値でも
    fn bytes(self) -> [u8; 20] {
        let Quadric { normals, textured, orientation, style } = self.quadric;
        let words = [normals.number(), u32::from(textured), orientation.number(), style.number(), self.on_error];
        let mut bytes = [0; 20];
        for (into, word) in bytes.chunks_exact_mut(4).zip(words) {
            into.copy_from_slice(&word.to_le_bytes());
        }
        bytes
    }
}

/// # 契約
/// - 拒む: 確保できないか書けなければ `End`
/// - 後: 初めの設定の GLUquadric の番地 (確保できなければ 0) @test(sake::guests gluquad::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 確保か書く途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, ()) -> Result<Reply, End>)]
fn new(ctx: &mut Ctx<'_, '_, Opengl32>, (): ()) -> Result<Reply, End> {
    let Some(at) = ctx.heap_alloc(20)? else { return Ok(Reply::Return(0)) };
    let kept = Kept { quadric: Quadric::NEW, on_error: 0 };
    Ok(Reply::after(ctx.write_or_raise(Va::new(at), &kept.bytes())?, Reply::Return(at)))
}

/// # 契約
/// - 拒む: ヒープのブロックでない番地は `End`
/// - 後: いつも 0。ブロックをヒープに返す (NULL は何もしない) @test(sake::guests gluquad::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えない
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (Va,)) -> Result<Reply, End>)]
fn delete(ctx: &mut Ctx<'_, '_, Opengl32>, (quad,): (Va,)) -> Result<Reply, End> {
    if quad.get() != 0 && !ctx.heap_free(quad.get()) {
        return Err(unsupported("gluDeleteQuadric", Opengl32Case::BrokenQuadric));
    }
    Ok(Reply::Return(0))
}

/// GLUquadric を読む。
///
/// # 契約
/// - 拒む: 読めなければ access violation の答え。中身が GLUquadric でなければ `End`
/// - 後: 設定 @test(sake::guests gluquad::the_default_host_matches_windows)
fn kept(ctx: &mut Ctx<'_, '_, Opengl32>, api: &'static str, quad: Va) -> Result<Result<Kept, Reply>, End> {
    let words = match ctx.read_or_raise::<[u32; 5]>(quad)? {
        Ok(words) => words,
        Err(reply) => return Ok(Err(reply)),
    };
    match Kept::read(words) {
        Some(kept) => Ok(Ok(kept)),
        None => Err(unsupported(api, Opengl32Case::BrokenQuadric)),
    }
}

/// 誤り `code` を知らせる関数があれば呼ぶ。
///
/// # 契約
/// - 後: 呼び出しか 0 @test(sake::guests gluquad::the_default_host_matches_windows)
///
/// 篩型で絞らない: どの値でも
fn report(on_error: u32, code: u32) -> Reply {
    if on_error == 0 { Reply::Return(0) } else { Reply::Call(Callback { target: on_error, args: vec![Arg::Value(code)], then: Resume::Value(0) }) }
}

/// 設定を `change` で変えて書き戻す。`change` が無ければ GLU_INVALID_ENUM を知らせる。
///
/// # 契約
/// - 拒む: [`kept`] と同じ
/// - 後: いつも 0 @test(sake::guests gluquad::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
fn set(ctx: &mut Ctx<'_, '_, Opengl32>, api: &'static str, quad: Va, change: impl FnOnce(Kept) -> Option<Kept>) -> Result<Reply, End> {
    let old = match kept(ctx, api, quad)? {
        Ok(old) => old,
        Err(reply) => return Ok(reply),
    };
    match change(old) {
        Some(new) => Ok(Reply::after(ctx.write_or_raise(quad, &new.bytes())?, Reply::Return(0))),
        None => Ok(report(old.on_error, INVALID_ENUM)),
    }
}

/// # 契約
/// - 拒む: [`set`] と同じ
/// - 後: 描き方を覚える @test(sake::guests gluquad::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (Va, GlEnum)) -> Result<Reply, End>)]
fn set_style(ctx: &mut Ctx<'_, '_, Opengl32>, (quad, style): (Va, GlEnum)) -> Result<Reply, End> {
    set(ctx, "gluQuadricDrawStyle", quad, |mut kept| {
        kept.quadric.style = DrawStyle::from_number(style.0)?;
        Some(kept)
    })
}

/// # 契約
/// - 拒む: [`set`] と同じ
/// - 後: 法線の作り方を覚える @test(sake::guests gluquad::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (Va, GlEnum)) -> Result<Reply, End>)]
fn set_normals(ctx: &mut Ctx<'_, '_, Opengl32>, (quad, normals): (Va, GlEnum)) -> Result<Reply, End> {
    set(ctx, "gluQuadricNormals", quad, |mut kept| {
        kept.quadric.normals = Normals::from_number(normals.0)?;
        Some(kept)
    })
}

/// # 契約
/// - 拒む: [`set`] と同じ
/// - 後: 法線の向きを覚える @test(sake::guests gluquad::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (Va, GlEnum)) -> Result<Reply, End>)]
fn set_orientation(ctx: &mut Ctx<'_, '_, Opengl32>, (quad, orientation): (Va, GlEnum)) -> Result<Reply, End> {
    set(ctx, "gluQuadricOrientation", quad, |mut kept| {
        kept.quadric.orientation = Orientation::from_number(orientation.0)?;
        Some(kept)
    })
}

/// # 契約
/// - 拒む: [`set`] と同じ
/// - 後: GLboolean (下の 8 ビット) を覚える @test(sake::guests gluquad::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (Va, GlEnum)) -> Result<Reply, End>)]
fn set_texture(ctx: &mut Ctx<'_, '_, Opengl32>, (quad, textured): (Va, GlEnum)) -> Result<Reply, End> {
    set(ctx, "gluQuadricTexture", quad, |mut kept| {
        kept.quadric.textured = textured.0 & 0xff != 0;
        Some(kept)
    })
}

/// # 契約
/// - 拒む: [`set`] と同じ
/// - 後: GLU_ERROR の関数を覚える。他の種類は GLU_INVALID_ENUM @test(sake::guests gluquad::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (Va, GlEnum, Va)) -> Result<Reply, End>)]
fn set_callback(ctx: &mut Ctx<'_, '_, Opengl32>, (quad, which, callback): (Va, GlEnum, Va)) -> Result<Reply, End> {
    set(ctx, "gluQuadricCallback", quad, |mut kept| {
        kept.on_error = callback.get();
        (which.0 == ON_ERROR).then_some(kept)
    })
}

/// 立体の呼び出しを途中で止める理由。
enum Halt {
    /// 走行を終える。
    End(End),
    /// この答えで戻る (描く先に触れられない例外)。
    Reply(Reply),
}

/// 立体の呼び出しを opengl32 に出す受け手。
struct Issue<'a, 'c, 'm> {
    /// 呼んだ所。
    ctx: &'a mut Ctx<'c, 'm, Opengl32>,
}

impl Sink for Issue<'_, '_, '_> {
    type Stop = Halt;

    fn put(&mut self, stroke: Stroke) -> Result<(), Halt> {
        let command = match stroke {
            Stroke::Begin(outline) => Command::Begin(outline.number()).into(),
            Stroke::End => Order::End,
            Stroke::Normal(to) => Command::Normal(to).into(),
            Stroke::TexCoord([s, t]) => Command::TexCoord([s, t, 0.0, 1.0]).into(),
            Stroke::Vertex([x, y, z]) => Command::Vertex([x, y, z, 1.0]).into(),
        };
        match submit(self.ctx, command) {
            Ok(Reply::Return(_)) => Ok(()),
            Ok(reply) => Err(Halt::Reply(reply)),
            Err(end) => Err(Halt::End(end)),
        }
    }
}

/// GLUquadric `quad` の設定で立体を描く。
///
/// # 契約
/// - 拒む: [`kept`] と同じ。法線の値の無い描き方と、描く先の画素を読み書きできないときは `End`
/// - 後: 0 か、範囲の外の引数を知らせる呼び出し @test(sake::guests gluquad::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く途中で止まる
fn drawn(ctx: &mut Ctx<'_, '_, Opengl32>, api: &'static str, quad: Va, shape: Shape) -> Result<Reply, End> {
    let Kept { quadric, on_error } = match kept(ctx, api, quad)? {
        Ok(kept) => kept,
        Err(reply) => return Ok(reply),
    };
    match draw(quadric, shape, &mut Issue { ctx }) {
        Ok(Ok(())) => Ok(Reply::Return(0)),
        Ok(Err(Fault::InvalidValue)) => Ok(report(on_error, INVALID_VALUE)),
        Ok(Err(Fault::UnsetNormals)) => Err(unsupported(api, Opengl32Case::UnsetNormals)),
        Err(Halt::Reply(reply)) => Ok(reply),
        Err(Halt::End(end)) => Err(end),
    }
}

/// # 契約
/// - 拒む: [`drawn`] と同じ
/// - 後: 球 @test(sake::guests gluquad::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, Then<(Va,), Then<[f64; 1], (GlInt, GlInt)>>) -> Result<Reply, End>)]
fn sphere(ctx: &mut Ctx<'_, '_, Opengl32>, Then((quad,), Then([radius], (slices, stacks))): Then<(Va,), Then<[f64; 1], (GlInt, GlInt)>>) -> Result<Reply, End> {
    drawn(ctx, "gluSphere", quad, Shape::Sphere(Sphere { radius, slices: slices.0, stacks: stacks.0 }))
}

/// # 契約
/// - 拒む: [`drawn`] と同じ
/// - 後: 円柱 @test(sake::guests gluquad::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, Then<(Va,), Then<[f64; 3], (GlInt, GlInt)>>) -> Result<Reply, End>)]
fn cylinder(ctx: &mut Ctx<'_, '_, Opengl32>, Then((quad,), Then([base, top, height], (slices, stacks))): Then<(Va,), Then<[f64; 3], (GlInt, GlInt)>>) -> Result<Reply, End> {
    drawn(ctx, "gluCylinder", quad, Shape::Cylinder(Cylinder { base, top, height, slices: slices.0, stacks: stacks.0 }))
}

/// # 契約
/// - 拒む: [`drawn`] と同じ
/// - 後: 一周の円盤 @test(sake::guests gluquad::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, Then<(Va,), Then<[f64; 2], (GlInt, GlInt)>>) -> Result<Reply, End>)]
fn disk(ctx: &mut Ctx<'_, '_, Opengl32>, Then((quad,), Then([inner, outer], (slices, loops))): Then<(Va,), Then<[f64; 2], (GlInt, GlInt)>>) -> Result<Reply, End> {
    drawn(ctx, "gluDisk", quad, Shape::Disk(Disk { inner, outer, slices: slices.0, loops: loops.0, start: 0.0, sweep: 360.0 }))
}

/// gluPartialDisk の引数。
type Partial = Then<(Va,), Then<[f64; 2], Then<(GlInt, GlInt), [f64; 2]>>>;

/// # 契約
/// - 拒む: [`drawn`] と同じ
/// - 後: 円盤の一部 @test(sake::guests gluquad::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, Partial) -> Result<Reply, End>)]
fn partial_disk(ctx: &mut Ctx<'_, '_, Opengl32>, Then((quad,), Then([inner, outer], Then((slices, loops), [start, sweep]))): Partial) -> Result<Reply, End> {
    drawn(ctx, "gluPartialDisk", quad, Shape::Disk(Disk { inner, outer, slices: slices.0, loops: loops.0, start, sweep }))
}
