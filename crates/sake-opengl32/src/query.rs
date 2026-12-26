//! 文脈の状態を読む関数 (glGet・glIsEnabled・glGetError・glGetString など)。

use sake_gl::query::Ask;
use sake_num::{Absent, OrAbsent};
use sake_gl::context::Context;
use sake_gl::error::GlError;
use sake_gl::shared::Shared;
use sake_gl::value::Value;

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::args::GlEnum;
use sake::win::ctx::Ctx;

use super::images::write_part;
use super::paint::fitted;
use super::{Opengl32, needs};

/// 状態を読む関数。
pub static APIS: [Api; 12] = [
    api!(Opengl32, "glGetBooleanv", get_state::<u8>),
    api!(Opengl32, "glGetClipPlane", get_clip_plane),
    api!(Opengl32, "glGetDoublev", get_state::<f64>),
    api!(Opengl32, "glGetError", get_error),
    api!(Opengl32, "glGetFloatv", get_state::<f32>),
    api!(Opengl32, "glGetIntegerv", get_state::<i32>),
    api!(Opengl32, "glGetLightfv", get_light::<f32>),
    api!(Opengl32, "glGetLightiv", get_light::<i32>),
    api!(Opengl32, "glGetMaterialfv", get_material::<f32>),
    api!(Opengl32, "glGetMaterialiv", get_material::<i32>),
    api!(Opengl32, "glGetString", get_string),
    api!(Opengl32, "glIsEnabled", is_enabled),
];

/// 今の文脈で `ask` に答えさせる。
///
/// # 契約
/// - 拒む: 今の文脈が無いか、`ask` が拒めば `None`
/// - 後: `ask` の答え。拒まれた誤りは文脈が覚える @test(sake::guests glstate::the_default_host_matches_windows)
/// - 変える: ctx
pub(super) fn ask<T>(ctx: &mut Ctx<'_, '_, Opengl32>, ask: impl FnOnce(&mut Context) -> Result<T, GlError>) -> Option<T> {
    ask_both(ctx, |context, _| ask(context))
}

/// 今の文脈と、その組の共にするもので `ask` に答えさせる。
///
/// # 契約
/// - 拒む: 今の文脈が無いか、`ask` が拒めば `None`
/// - 後: `ask` の答え。拒まれた誤りは文脈が覚える @test(sake::guests gltexname::the_default_host_matches_windows)
/// - 変える: ctx
pub(super) fn ask_both<T>(ctx: &mut Ctx<'_, '_, Opengl32>, ask: impl FnOnce(&mut Context, &mut Shared) -> Result<T, GlError>) -> Option<T> {
    let thread = ctx.thread();
    let (state, shared) = ctx.dll_mut().current_state(thread)?;
    match ask(state, shared) {
        Ok(answer) => Some(answer),
        Err(error) => {
            state.record(error);
            None
        }
    }
}

/// 名前 `name` の今の値 (glGet)。
///
/// # 契約
/// - 拒む: 今の文脈が無いか、読めない名前なら `None`
/// - 後: 今の値。ラスタの位置と色のビット数は、描く先の今の面で決まる @test(sake::guests glshare::the_default_host_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: ゲストの渡すどの語でも (知らない語は拒む)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, u32) -> Option<Vec<Value>>)]
fn read(ctx: &mut Ctx<'_, '_, Opengl32>, name: u32) -> Option<Vec<Value>> {
    let thread = ctx.thread();
    fitted(ctx)?;
    let look = ctx.dll_mut().stage(thread)?.frame.look();
    ask(ctx, |state| state.get(name, look))
}

/// 状態の値を書く型 (glGetBooleanv から glGetDoublev の、読む側の型)。
pub(super) trait Written {
    /// 一つの値のバイト。
    type Bytes: IntoIterator<Item = u8>;

    /// 一つの値のバイト数。
    const SIZE: u32;

    /// 値 `value` のバイト。
    ///
    /// # 契約
    /// - 後: この型にした値 @test(sake::guests glstate::the_default_host_matches_windows)
    fn written(value: Value) -> Self::Bytes;
}

impl Written for u8 {
    type Bytes = [u8; 1];

    const SIZE: u32 = 1;

    fn written(value: Value) -> [u8; 1] {
        [u8::from(value.boolean())]
    }
}

impl Written for i32 {
    type Bytes = [u8; 4];

    const SIZE: u32 = 4;

    fn written(value: Value) -> [u8; 4] {
        value.integer().to_le_bytes()
    }
}

impl Written for f32 {
    type Bytes = [u8; 4];

    const SIZE: u32 = 4;

    fn written(value: Value) -> [u8; 4] {
        value.float().to_le_bytes()
    }
}

impl Written for f64 {
    type Bytes = [u8; 8];

    const SIZE: u32 = 8;

    fn written(value: Value) -> [u8; 8] {
        value.double().to_le_bytes()
    }
}

/// `values` のそれぞれを型 `T` にして番地 `at` から並べて書く。値が無ければ何も書かない。
///
/// # 契約
/// - 拒む: 書けない番地は access violation
/// - 後: 値を一つずつ、順に並べて書いた。書けない値の前の値は残る @test(sake::guests glstate::the_default_host_matches_windows) @test(sake::guests glfault::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
#[flux_rs::spec(fn<T>(&mut Ctx<Opengl32>, Va, Option<Vec<Value>>) -> Result<Reply, End>)]
pub(super) fn store<T: Written>(ctx: &mut Ctx<'_, '_, Opengl32>, at: Va, values: Option<Vec<Value>>) -> Result<Reply, End> {
    let Some(values) = values else { return Ok(Reply::Return(0)) };
    let bytes = values.into_iter().flat_map(T::written).collect::<Vec<_>>();
    Ok(write_part(ctx, at, &bytes, T::SIZE)?.absent(Absent::NotFound, Reply::Return(0)))
}

/// # 契約
/// - 拒む: 書けない番地は access violation
/// - 後: 名前の値を型 `T` で書く。誤りと、文脈の無いときは何も書かない @test(sake::guests glstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
#[flux_rs::spec(fn<T>(&mut Ctx<Opengl32>, (GlEnum, Va)) -> Result<Reply, End>)]
fn get_state<T: Written>(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(name), at): (GlEnum, Va)) -> Result<Reply, End> {
    let values = read(ctx, name);
    store::<T>(ctx, at, values)
}

/// # 契約
/// - 拒む: 書けない番地は access violation
/// - 後: 光の値を型 `T` で書く。誤りと、文脈の無いときは何も書かない @test(sake::guests glstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
#[flux_rs::spec(fn<T>(&mut Ctx<Opengl32>, (GlEnum, GlEnum, Va)) -> Result<Reply, End>)]
fn get_light<T: Written>(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(light), GlEnum(name), at): (GlEnum, GlEnum, Va)) -> Result<Reply, End> {
    let values = ask(ctx, |state| state.light(Ask { of: light, name }));
    store::<T>(ctx, at, values)
}

/// # 契約
/// - 拒む: 書けない番地は access violation
/// - 後: 材質の値を型 `T` で書く。誤りと、文脈の無いときは何も書かない @test(sake::guests glstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
#[flux_rs::spec(fn<T>(&mut Ctx<Opengl32>, (GlEnum, GlEnum, Va)) -> Result<Reply, End>)]
fn get_material<T: Written>(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(face), GlEnum(name), at): (GlEnum, GlEnum, Va)) -> Result<Reply, End> {
    let values = ask(ctx, |state| state.material(Ask { of: face, name }));
    store::<T>(ctx, at, values)
}

/// # 契約
/// - 拒む: 書けない番地は access violation
/// - 後: 目の座標の式を倍精度で書く。誤りと、文脈の無いときは何も書かない @test(sake::guests glset::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, Va)) -> Result<Reply, End>)]
fn get_clip_plane(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(plane), at): (GlEnum, Va)) -> Result<Reply, End> {
    let values = ask(ctx, |state| state.plane(plane));
    store::<f64>(ctx, at, values)
}

/// # 契約
/// - 拒む: なし
/// - 後: 最初の誤りの語で、誤りは消える。文脈が無いか glBegin と glEnd の間は GL_INVALID_OPERATION @test(sake::guests glstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, ()) -> Result<Reply, End>)]
fn get_error(ctx: &mut Ctx<'_, '_, Opengl32>, (): ()) -> Result<Reply, End> {
    let thread = ctx.thread();
    let error = match ctx.dll_mut().current_state(thread) {
        Some((state, _)) => state.ask_error(),
        None => Some(GlError::InvalidOperation),
    };
    Ok(Reply::Return(error.map(GlError::code).absent(Absent::Unset, 0)))
}

/// # 契約
/// - 拒む: なし
/// - 後: 機能が入っていれば 1。誤りと、文脈の無いときは 0 @test(sake::guests glstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum,)) -> Result<Reply, End>)]
fn is_enabled(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(cap),): (GlEnum,)) -> Result<Reply, End> {
    let on = ask(ctx, |state| state.enabled(cap)).absent(Absent::Unset, false);
    Ok(Reply::Return(u32::from(on)))
}

/// # 契約
/// - 拒む: 文字列の置き場を確保できなければ `End`
/// - 後: 名前の文字列の番地 (同じ名前は同じ番地)。誤りと、文脈の無いときは NULL @test(sake::guests glstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum,)) -> Result<Reply, End>)]
fn get_string(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(name),): (GlEnum,)) -> Result<Reply, End> {
    let Some(text) = ask(ctx, |_| Context::text(name)) else { return Ok(Reply::Return(0)) };
    Ok(Reply::Return(needs::text_address(ctx, text)?.get()))
}
