//! glu32 の行列・投影・画像・文字列の関数。行列は今の文脈の opengl32 の呼び出しと同じ道で掛けるので、状態は opengl32 のもの。

use sake_gl::command::Command;
use sake_gl::component::Component;
use sake_cpu::f80::{F80, Function, Rounding, Trig};
use sake_gl::image::{Element, Image, Packing, PixelFormat};
use sake_gl::glu::scale::{Extent as Size2, LEVEL_TYPE, Refusal, Sheet, Words, image_of, row_piece};
use sake_gl::order::{Kept, NewLevel, Order, Row};
use sake_gl::pixel::Store;
use sake_gl::texture::{LARGEST, Target};
use sake_gl::texture::upload::Size;
use sake_gl::glu::{Camera, GluString, Lens, Port, Region, Turn, View};
use sake_gl::matrix::Matrix;

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;

use sake::win::api::{Api, api};
use sake::win::args::{GlEnum, GlInt};
use sake::win::ctx::{Ctx, Then};

use super::Opengl32;
use super::images::{Pixels, bytes_of, place, write_part};
use super::query::ask;
use super::needs::place_strings;
use super::orders::submit;
use super::transform::{matrix, sides};

sake::win::leaf::leaf!(Glu32);

/// この DLL の関数の表。
static TABLES: &[&[sake::win::api::Api]] = &[&APIS];

/// glu32 の関数。
pub static APIS: [Api; 12] = [
    api!(Glu32, "gluBuild1DMipmaps", build_line),
    api!(Glu32, "gluBuild2DMipmaps", build_plane),
    api!(Glu32, "gluErrorString", error_string),
    api!(Glu32, "gluErrorUnicodeStringEXT", wide_error_string),
    api!(Glu32, "gluGetString", get_string),
    api!(Glu32, "gluLookAt", look_at),
    api!(Glu32, "gluOrtho2D", ortho),
    api!(Glu32, "gluPerspective", perspective),
    api!(Glu32, "gluPickMatrix", pick_matrix),
    api!(Glu32, "gluProject", project),
    api!(Glu32, "gluScaleImage", scale_image),
    api!(Glu32, "gluUnProject", unproject),
];

/// # 契約
/// - 拒む: 描く先の画素を読み書きできなければ `End`
/// - 後: いつも 0。手前 -1、奥 1 の glOrtho @test(sake::guests glumatrix::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く先を読み書きする途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, [f64; 4]) -> Result<Reply, End>)]
fn ortho(ctx: &mut Ctx<'_, '_, Opengl32>, [left, right, bottom, top]: [f64; 4]) -> Result<Reply, End> {
    submit(ctx, Command::Ortho(sides([left, right, bottom, top, -1.0, 1.0])).into())
}

/// x87 の FSIN・FCOS を倍精度に丸めた値 (Windows の glu32 の 32 ビットの三角関数)。範囲 (2^63 未満) の外の角は、命令が値を
/// 変えないので引数のまま。
///
/// # 契約
/// - 後: 66 ビットの π で簡約した値 @test(angles_use_the_x87_pi)
///
/// 篩型で絞らない: どの値でも
#[flux_rs::spec(fn(f64, Function) -> f64)]
fn x87(angle: f64, function: Function) -> f64 {
    match F80::from_f64_bits(angle.to_bits()).value.trig(function, Rounding::Nearest) {
        Trig::Values(answer, _) => f64::from_bits(answer.value.to_f64_bits(Rounding::Nearest).0),
        Trig::OutOfRange => angle,
    }
}

/// # 契約
/// - 拒む: 描く先の画素を読み書きできなければ `End`
/// - 後: いつも 0。[`Lens::matrix`] を掛ける。行列が無ければ何もしない @test(sake::guests glumatrix::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く先を読み書きする途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, [f64; 4]) -> Result<Reply, End>)]
fn perspective(ctx: &mut Ctx<'_, '_, Opengl32>, [fovy, aspect, near, far]: [f64; 4]) -> Result<Reply, End> {
    let lens = Lens { fovy, aspect, near, far };
    let turn = Turn { sine: x87(lens.radians(), Function::Sin), cosine: x87(lens.radians(), Function::Cos) };
    match lens.matrix(turn) {
        Some(parts) => submit(ctx, Command::MultMatrix(matrix(parts)).into()),
        None => Ok(Reply::Return(0)),
    }
}

/// # 契約
/// - 拒む: 描く先の画素を読み書きできなければ `End`
/// - 後: いつも 0。向きの行列を掛けてから、目の位置の逆へ動かす @test(sake::guests glumatrix::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く先を読み書きする途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, [f64; 9]) -> Result<Reply, End>)]
fn look_at(ctx: &mut Ctx<'_, '_, Opengl32>, [ex, ey, ez, cx, cy, cz, ux, uy, uz]: [f64; 9]) -> Result<Reply, End> {
    let camera = Camera { eye: [ex, ey, ez], center: [cx, cy, cz], up: [ux, uy, uz] };
    submit(ctx, Command::MultMatrix(matrix(camera.turn())).into())?;
    let [x, y, z] = [-ex, -ey, -ez].map(Component::number);
    submit(ctx, Command::MultMatrix(Matrix::translation(x, y, z)).into())
}

/// # 契約
/// - 拒む: 読めない窓は access violation。描く先の画素を読み書きできなければ `End`
/// - 後: いつも 0。範囲に大きさがあれば、移動してから伸ばす @test(sake::guests glumatrix::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むか、描く先を読み書きする途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, Then<[f64; 4], (Va,)>) -> Result<Reply, End>)]
fn pick_matrix(ctx: &mut Ctx<'_, '_, Opengl32>, Then([x, y, width, height], (port,)): Then<[f64; 4], (Va,)>) -> Result<Reply, End> {
    let region = Region { x, y, width, height };
    if !region.has_area() {
        return Ok(Reply::Return(0));
    }
    let [x, y, width, height] = match ctx.read_or_raise::<[i32; 4]>(port)? {
        Ok(port) => port,
        Err(reply) => return Ok(reply),
    };
    let (shift, grow) = region.steps(Port { x, y, width, height });
    let [x, y, z] = shift;
    submit(ctx, Command::MultMatrix(Matrix::translation(x, y, z)).into())?;
    submit(ctx, Command::Scale(grow).into())
}

/// gluProject と gluUnProject の引数。三つの座標の後の、行列と窓と答えの番地。
type Mapping = Then<[f64; 3], (Va, Va, Va, Va, Va, Va)>;

/// 行列と窓を読んで `map` した点を書く。書けば 1、点が無ければ何も書かず 0。
///
/// # 契約
/// - 拒む: 読めない行列と窓、書けない答えは access violation
/// - 後: 答えは 0 か 1 @test(sake::guests glumatrix::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
fn mapped(ctx: &mut Ctx<'_, '_, Opengl32>, Then(point, (model, projection, port, x, y, z)): Mapping, map: fn(&View, [f64; 3]) -> Option<[f64; 3]>) -> Result<Reply, End> {
    let model = match ctx.read_or_raise::<[f64; 16]>(model)? {
        Ok(model) => model,
        Err(reply) => return Ok(reply),
    };
    let projection = match ctx.read_or_raise::<[f64; 16]>(projection)? {
        Ok(projection) => projection,
        Err(reply) => return Ok(reply),
    };
    let [left, bottom, width, height] = match ctx.read_or_raise::<[i32; 4]>(port)? {
        Ok(port) => port,
        Err(reply) => return Ok(reply),
    };
    let view = View { model, projection, port: Port { x: left, y: bottom, width, height } };
    let Some(made) = map(&view, point) else { return Ok(Reply::Return(0)) };
    for (out, value) in [x, y, z].into_iter().zip(made) {
        if let Err(reply) = ctx.write_or_raise(out, &value.to_le_bytes())? {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(1))
}

/// # 契約
/// - 拒む: [`mapped`] と同じ
/// - 後: [`View::project`] の点 @test(sake::guests glumatrix::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, Mapping) -> Result<Reply, End>)]
fn project(ctx: &mut Ctx<'_, '_, Opengl32>, mapping: Mapping) -> Result<Reply, End> {
    mapped(ctx, mapping, View::project)
}

/// # 契約
/// - 拒む: [`mapped`] と同じ
/// - 後: [`View::unproject`] の点 @test(sake::guests glumatrix::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, Mapping) -> Result<Reply, End>)]
fn unproject(ctx: &mut Ctx<'_, '_, Opengl32>, mapping: Mapping) -> Result<Reply, End> {
    mapped(ctx, mapping, View::unproject)
}

/// 文字列 `name` の番地。無い名前は 0。初めて求められたときに全ての文字列を一つの領域に置く。
///
/// # 契約
/// - 拒む: 確保できないか書けなければ `End` (尽きれば `Limit`)
/// - 後: 同じ名前は同じ番地 @test(sake::guests glumatrix::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 確保か書く途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, GluString) -> Result<Reply, End>)]
fn address(ctx: &mut Ctx<'_, '_, Opengl32>, name: GluString) -> Result<Reply, End> {
    if ctx.dll().glu_texts.is_empty() {
        let placed = place_strings(ctx, GluString::all().filter_map(|name| name.bytes().map(|bytes| (name, bytes))))?;
        ctx.dll_mut().glu_texts = placed;
    }
    let found = ctx.dll().glu_texts.iter().find(|(known, _)| *known == name);
    Ok(Reply::Return(match found {
        Some((_, at)) => at.get(),
        None => 0,
    }))
}

/// # 契約
/// - 拒む: [`address`] と同じ
/// - 後: 誤りの文の番地、知らない番号は NULL @test(sake::guests glumatrix::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 確保か書く途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum,)) -> Result<Reply, End>)]
fn error_string(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(code),): (GlEnum,)) -> Result<Reply, End> {
    address(ctx, GluString::Error(code))
}

/// # 契約
/// - 拒む: [`address`] と同じ
/// - 後: 誤りの広い文字の文の番地、知らない番号は NULL @test(sake::guests glumatrix::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 確保か書く途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum,)) -> Result<Reply, End>)]
fn wide_error_string(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(code),): (GlEnum,)) -> Result<Reply, End> {
    address(ctx, GluString::Wide(code))
}

/// # 契約
/// - 拒む: [`address`] と同じ
/// - 後: glu32 の文字列の番地、知らない名前は NULL @test(sake::guests glumatrix::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 確保か書く途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum,)) -> Result<Reply, End>)]
fn get_string(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(name),): (GlEnum,)) -> Result<Reply, End> {
    address(ctx, GluString::Name(name))
}

/// gluScaleImage の引数: 形式、入力の幅と高さと型と番地、出力の幅と高さと型と番地。
type Scaling = (GlEnum, GlInt, GlInt, GlEnum, Va, GlInt, GlInt, GlEnum, Va);

/// glBegin と glEnd の外で、今の画素の並び (GL_UNPACK_*・GL_PACK_*)。
///
/// # 契約
/// - 後: 文脈が無ければ `None`。間で呼べば GL_INVALID_OPERATION を記録して `None` @test(sake::guests gluimage::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く先を読み書きする途中で止まる
fn stores(ctx: &mut Ctx<'_, '_, Opengl32>) -> Option<[Store; 2]> {
    ask(ctx, |context| context.outside().map(|()| [context.unpack, context.pack]))
}

/// 番地 `from` の画像 `image` を、並び `store` で読む。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`。読めない番地は access violation の答え、持てない大きさの画像は [`Refusal::Memory`] の答え
/// - 後: 画像の成分 @test(sake::guests gluimage::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
fn sheet_at(ctx: &mut Ctx<'_, '_, Opengl32>, image: &Image, store: Store, from: Va) -> Result<Result<Sheet, Reply>, End> {
    if (Size2 { width: image.width, height: image.height }).values(image.format.parts().len()).is_none() {
        return Ok(Err(Reply::Return(Refusal::Memory.code())));
    }
    let mut rows = Vec::new();
    for row in 0..image.height {
        let piece = row_piece(image, &store, row);
        let (bytes, stopped) = bytes_of(ctx, &Pixels::Guest(store, from), &piece, image.unit(false))?;
        if let Some(reply) = stopped {
            return Ok(Err(reply));
        }
        rows.push(bytes);
    }
    Ok(Ok(Sheet::read(image, &store, &rows)))
}

/// # 契約
/// - 拒む: kome の失敗なら `End`。触れられない番地は access violation
/// - 後: 0 か [`Refusal::code`]。大きさのどれかが 0 なら何もしない @test(sake::guests gluimage::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読み書きの途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, Scaling) -> Result<Reply, End>)]
fn scale_image(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(format), GlInt(wide), GlInt(high), GlEnum(given), from, GlInt(width), GlInt(height), GlEnum(made), to): Scaling) -> Result<Reply, End> {
    let refused = |refusal: Refusal| Ok(Reply::Return(refusal.code()));
    if [wide, high, width, height].contains(&0) {
        return Ok(Reply::Return(0));
    }
    let (Some(source), Some(target)) = (extent(wide, high), extent(width, height)) else { return refused(Refusal::Value) };
    let (source, target) = match (image_of(Words { format, kind: given }, source), image_of(Words { format, kind: made }, target)) {
        (Ok(source), Ok(target)) => (source, target),
        (Err(refusal), _) | (_, Err(refusal)) => return refused(refusal),
    };
    let Some([unpack, pack]) = stores(ctx) else { return refused(Refusal::Unready) };
    let size = Size2 { width: target.width, height: target.height };
    let read = match sheet_at(ctx, &source, unpack, from)? {
        Ok(read) => read,
        Err(reply) => return Ok(reply),
    };
    let Some(scaled) = read.scaled(size) else { return refused(Refusal::Memory) };
    for row in 0..target.height {
        let piece = row_piece(&target, &pack, row);
        let start = place(to, &piece);
        // 一画素が一ビットの画像は、他のビットを残すので、今のバイトを読む。
        let old = if target.packing == Packing::Bits {
            let (bytes, stopped) = bytes_of(ctx, &Pixels::Guest(pack, to), &piece, 1)?;
            if let Some(reply) = stopped {
                return Ok(reply);
            }
            bytes
        } else {
            Vec::new()
        };
        if let Some(reply) = write_part(ctx, start, &scaled.written(&target, &pack, row, &old), target.unit(false))? {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(0))
}

/// gluBuild*Mipmaps の呼び出し。
#[derive(Clone, Copy)]
struct Build {
    /// テクスチャの次元。
    target: Target,
    /// テクスチャの語。
    word: u32,
    /// 中の形式 (成分の数)。
    internal: i32,
    /// 渡す画像の幅と高さ。
    size: [i32; 2],
    /// 形式と型の語。
    kind: [u32; 2],
    /// 画像の番地。
    from: Va,
}

/// 画像を一番近い 2 のべき乗の大きさにして、一画素まで半分にした段を glTexImage で渡す。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`。触れられない番地は access violation
/// - 後: 0 か [`Refusal::code`]。段の引数の誤りは glTexImage の誤り @test(sake::guests gluimage::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読み書きの途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, Build) -> Result<Reply, End>)]
fn build(ctx: &mut Ctx<'_, '_, Opengl32>, Build { target, word, internal, size: [wide, high], kind, from }: Build) -> Result<Reply, End> {
    let [format, given] = kind;
    let refused = |refusal: Refusal| Ok(Reply::Return(refusal.code()));
    let source = match extent(wide, high) {
        Some(size) if size.width > 0 && size.height > 0 => size,
        Some(_) | None => return refused(Refusal::Value),
    };
    let source = match image_of(Words { format, kind: given }, source) {
        Ok(image) if !matches!(image.format, PixelFormat::DepthComponent | PixelFormat::StencilIndex) => image,
        Ok(_) => return refused(Refusal::Enum),
        Err(refusal) => return refused(refusal),
    };
    let Some([unpack, _]) = stores(ctx) else { return refused(Refusal::Unready) };
    // 覚えていた誤りは、ここで取り出されて無くなる。
    ask(ctx, |context| {
        context.ask_error();
        Ok(())
    });
    let whole = Size2 { width: source.width, height: source.height };
    let read = match sheet_at(ctx, &source, unpack, from)? {
        Ok(read) => read,
        Err(reply) => return Ok(reply),
    };
    let mut level = read.scaled(whole.rounded(LARGEST));
    for number in 0.. {
        let Some(sheet) = level else { break };
        let image = Image { width: sheet.size.width, height: sheet.size.height, packing: Packing::Elements(Element::UnsignedShort), ..source };
        let rows = (0..).zip(sheet.packed(&image)).map(|(row, bytes)| Row { at: row_piece(&image, &Sheet::PACKED, row).at, bytes }).collect();
        let new = NewLevel { target, word, level: number, internal: internal.cast_unsigned(), size: Size { width: image.width.cast_signed(), height: image.height.cast_signed(), border: 0 } };
        submit(ctx, Order::LoadTexture(new, [format, LEVEL_TYPE], Some(Kept::new(Sheet::PACKED, rows))))?;
        level = sheet.next();
    }
    Ok(Reply::Return(0))
}

/// # 契約
/// - 拒む: kome の失敗なら `End`。触れられない番地は access violation
/// - 後: [`build`] の、高さが 1 の一次元の形 @test(sake::guests gluimage::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読み書きの途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, GlInt, GlInt, GlEnum, GlEnum, Va)) -> Result<Reply, End>)]
fn build_line(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(word), GlInt(internal), GlInt(width), GlEnum(format), GlEnum(kind), from): (GlEnum, GlInt, GlInt, GlEnum, GlEnum, Va)) -> Result<Reply, End> {
    build(ctx, Build { target: Target::Line, word, internal, size: [width, 1], kind: [format, kind], from })
}

/// # 契約
/// - 拒む: kome の失敗なら `End`。触れられない番地は access violation
/// - 後: [`build`] の二次元の形 @test(sake::guests gluimage::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読み書きの途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, GlInt, GlInt, GlInt, GlEnum, GlEnum, Va)) -> Result<Reply, End>)]
fn build_plane(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(word), GlInt(internal), GlInt(width), GlInt(height), GlEnum(format), GlEnum(kind), from): (GlEnum, GlInt, GlInt, GlInt, GlEnum, GlEnum, Va)) -> Result<Reply, End> {
    build(ctx, Build { target: Target::Plane, word, internal, size: [width, height], kind: [format, kind], from })
}

/// 負でない幅と高さ。
///
/// # 契約
/// - 後: どちらかが負なら `None` @test(sake::guests gluimage::the_default_host_matches_windows)
///
/// 篩型で絞らない: どの値でも
fn extent(width: i32, height: i32) -> Option<Size2> {
    let (Ok(width), Ok(height)) = (u32::try_from(width), u32::try_from(height)) else { return None };
    Some(Size2 { width, height })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn angles_use_the_x87_pi() {
        assert_eq!(x87(core::f64::consts::FRAC_PI_2, Function::Cos).to_bits(), 0x3c91_a600_0000_0000);
    }
}
