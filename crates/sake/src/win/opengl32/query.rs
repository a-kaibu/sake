//! 文脈の状態を読む関数 (glGet・glIsEnabled・glGetError・glGetString など)。

use sake_gl::context::Context;
use sake_gl::error::GlError;
use sake_gl::value::Value;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api};
use crate::win::args::GlEnum;
use crate::win::ctx::Ctx;

use super::paint::fitted;
use super::{Opengl32, needs};

/// 状態を読む関数。
pub static APIS: [Api; 12] = [
    api!(Opengl32, "glGetBooleanv", typed get_booleans),
    api!(Opengl32, "glGetClipPlane", typed get_clip_plane),
    api!(Opengl32, "glGetDoublev", typed get_doubles),
    api!(Opengl32, "glGetError", typed get_error),
    api!(Opengl32, "glGetFloatv", typed get_floats),
    api!(Opengl32, "glGetIntegerv", typed get_integers),
    api!(Opengl32, "glGetLightfv", typed light_floats),
    api!(Opengl32, "glGetLightiv", typed light_integers),
    api!(Opengl32, "glGetMaterialfv", typed material_floats),
    api!(Opengl32, "glGetMaterialiv", typed material_integers),
    api!(Opengl32, "glGetString", typed get_string),
    api!(Opengl32, "glIsEnabled", typed is_enabled),
];

/// 今の文脈で `ask` に答えさせる。
///
/// # 契約
/// - 拒む: 今の文脈が無いか、`ask` が拒めば `None`
/// - 後: `ask` の答え。拒まれた誤りは文脈が覚える @test(sake::guests glstate::the_default_host_matches_windows)
/// - 変える: ctx
pub(super) fn ask<T>(ctx: &mut Ctx<'_, '_, Opengl32>, ask: impl FnOnce(&mut Context) -> Result<T, GlError>) -> Option<T> {
    let thread = ctx.thread();
    let state = ctx.dll_mut().current_state(thread)?;
    match ask(state) {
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
    let look = ctx.dll_mut().stage(thread)?.1.look();
    ask(ctx, |state| state.get(name, look))
}

/// `values` のそれぞれを `bytes` にして番地 `at` から並べて書く。値が無ければ何も書かない。
///
/// # 契約
/// - 拒む: 書けない番地は access violation
/// - 後: 値の順に並べて書いた @test(sake::guests glstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: どの値でも (受け取って写すだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, Va, Option<Vec<Value>>, fn(Value) -> [u8; N]) -> Result<Reply, End>)]
fn store<const N: usize>(ctx: &mut Ctx<'_, '_, Opengl32>, at: Va, values: Option<Vec<Value>>, bytes: fn(Value) -> [u8; N]) -> Result<Reply, End> {
    let Some(values) = values else { return Ok(Reply::Return(0)) };
    let bytes = values.into_iter().flat_map(bytes).collect::<Vec<_>>();
    Ok(match ctx.write_or_raise(at, &bytes)? {
        Ok(()) => Reply::Return(0),
        Err(reply) => reply,
    })
}

/// # 契約
/// - 拒む: 書けない番地は access violation
/// - 後: 名前の値を真偽のバイトで書く。誤りと、文脈の無いときは何も書かない @test(sake::guests glstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, Va)) -> Result<Reply, End>)]
fn get_booleans(ctx: &mut Ctx<'_, '_, Opengl32>, (name, at): (GlEnum, Va)) -> Result<Reply, End> {
    let values = read(ctx, name.0);
    store(ctx, at, values, |value| [u8::from(value.boolean())])
}

/// # 契約
/// - 拒む: 書けない番地は access violation
/// - 後: 名前の値を整数で書く。誤りと、文脈の無いときは何も書かない @test(sake::guests glstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, Va)) -> Result<Reply, End>)]
fn get_integers(ctx: &mut Ctx<'_, '_, Opengl32>, (name, at): (GlEnum, Va)) -> Result<Reply, End> {
    let values = read(ctx, name.0);
    store(ctx, at, values, |value| value.integer().to_le_bytes())
}

/// # 契約
/// - 拒む: 書けない番地は access violation
/// - 後: 名前の値を単精度で書く。誤りと、文脈の無いときは何も書かない @test(sake::guests glstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, Va)) -> Result<Reply, End>)]
fn get_floats(ctx: &mut Ctx<'_, '_, Opengl32>, (name, at): (GlEnum, Va)) -> Result<Reply, End> {
    let values = read(ctx, name.0);
    store(ctx, at, values, |value| value.float().to_le_bytes())
}

/// # 契約
/// - 拒む: 書けない番地は access violation
/// - 後: 名前の値を倍精度で書く。誤りと、文脈の無いときは何も書かない @test(sake::guests glstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, Va)) -> Result<Reply, End>)]
fn get_doubles(ctx: &mut Ctx<'_, '_, Opengl32>, (name, at): (GlEnum, Va)) -> Result<Reply, End> {
    let values = read(ctx, name.0);
    store(ctx, at, values, |value| value.double().to_le_bytes())
}

/// # 契約
/// - 拒む: 書けない番地は access violation
/// - 後: 名前の値を単精度で書く。誤りと、文脈の無いときは何も書かない @test(sake::guests glstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, GlEnum, Va)) -> Result<Reply, End>)]
fn light_floats(ctx: &mut Ctx<'_, '_, Opengl32>, (light, name, at): (GlEnum, GlEnum, Va)) -> Result<Reply, End> {
    let values = ask(ctx, |state| state.light(light.0, name.0));
    store(ctx, at, values, |value| value.float().to_le_bytes())
}

/// # 契約
/// - 拒む: 書けない番地は access violation
/// - 後: 名前の値を整数で書く。誤りと、文脈の無いときは何も書かない @test(sake::guests glstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, GlEnum, Va)) -> Result<Reply, End>)]
fn light_integers(ctx: &mut Ctx<'_, '_, Opengl32>, (light, name, at): (GlEnum, GlEnum, Va)) -> Result<Reply, End> {
    let values = ask(ctx, |state| state.light(light.0, name.0));
    store(ctx, at, values, |value| value.integer().to_le_bytes())
}

/// # 契約
/// - 拒む: 書けない番地は access violation
/// - 後: 名前の値を単精度で書く。誤りと、文脈の無いときは何も書かない @test(sake::guests glstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, GlEnum, Va)) -> Result<Reply, End>)]
fn material_floats(ctx: &mut Ctx<'_, '_, Opengl32>, (face, name, at): (GlEnum, GlEnum, Va)) -> Result<Reply, End> {
    let values = ask(ctx, |state| state.material(face.0, name.0));
    store(ctx, at, values, |value| value.float().to_le_bytes())
}

/// # 契約
/// - 拒む: 書けない番地は access violation
/// - 後: 名前の値を整数で書く。誤りと、文脈の無いときは何も書かない @test(sake::guests glstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, GlEnum, Va)) -> Result<Reply, End>)]
fn material_integers(ctx: &mut Ctx<'_, '_, Opengl32>, (face, name, at): (GlEnum, GlEnum, Va)) -> Result<Reply, End> {
    let values = ask(ctx, |state| state.material(face.0, name.0));
    store(ctx, at, values, |value| value.integer().to_le_bytes())
}

/// # 契約
/// - 拒む: 書けない番地は access violation
/// - 後: 目の座標の式を倍精度で書く。誤りと、文脈の無いときは何も書かない @test(sake::guests glset::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, Va)) -> Result<Reply, End>)]
fn get_clip_plane(ctx: &mut Ctx<'_, '_, Opengl32>, (plane, at): (GlEnum, Va)) -> Result<Reply, End> {
    let values = ask(ctx, |state| state.plane(plane.0));
    store(ctx, at, values, |value| value.double().to_le_bytes())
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
        Some(state) => state.ask_error(),
        None => Some(GlError::InvalidOperation),
    };
    Ok(Reply::Return(error.map_or(0, GlError::code)))
}

/// # 契約
/// - 拒む: なし
/// - 後: 機能が入っていれば 1。誤りと、文脈の無いときは 0 @test(sake::guests glstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum,)) -> Result<Reply, End>)]
fn is_enabled(ctx: &mut Ctx<'_, '_, Opengl32>, (cap,): (GlEnum,)) -> Result<Reply, End> {
    let on = ask(ctx, |state| state.enabled(cap.0)).unwrap_or(false);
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
fn get_string(ctx: &mut Ctx<'_, '_, Opengl32>, (name,): (GlEnum,)) -> Result<Reply, End> {
    let Some(text) = ask(ctx, |_| Context::text(name.0)) else { return Ok(Reply::Return(0)) };
    Ok(Reply::Return(needs::text_address(ctx, text)?.get()))
}
