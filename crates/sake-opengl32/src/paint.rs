//! 面に描く関数の道 (今の文脈と面を引き、前の面の画素を描く先と出し入れする) と、ゲストのメモリの画像の要らない関数。

use sake_geom::Size;
use sake_geom::Point;
use core::ops::Range;

use sake_gl::context::Context;
use sake_gl::error::GlError;
use sake_gl::frame::clear::Buffers;
use sake_gl::frame::copy::Copy;
use sake_gl::frame::pen::writable;
use sake_gl::frame::{Frame, Plane, planes, read_plane};
use sake_gl::order::Order;

use sake::end::End;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{Coord, Extent, GlBits, GlEnum};
use crate::cases::Opengl32Case;
use sake::win::ctx::Ctx;
use sake_gdi32::Hgdi;

use super::commands::Do;
use super::contexts::Stage;
use super::answers::{Aim, Answer, Seen, Target};
use super::query::ask;
use super::{Opengl32, needs};

/// 面を消す関数と、面の中で写す関数。
pub static APIS: [Api; 3] = [
    api!(Opengl32, "glAccum", Do(|(GlEnum(operation), value): (GlEnum, f32)| Order::Accum(operation, value))),
    api!(Opengl32, "glClear", Do(|(GlBits(bits),): (GlBits,)| Order::Clear(bits))),
    api!(Opengl32, "glCopyPixels", Do(|(Coord(x), Coord(y), Extent(width), Extent(height), GlEnum(source)): (Coord, Coord, Extent, Extent, GlEnum)| Order::CopyPixels([x, y, width, height], source))),
];

/// 面への触れ方。前の面の画素を描く先から読むか、描く先へ書くかが決まる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Touch {
    /// 描く (glDrawBuffer の面の、書いてよい行)。
    Draw,
    /// 読む (glReadBuffer の面)。
    Read,
    /// 読んで描く。
    Both,
}

/// 今の文脈で、glBegin と glEnd の外の呼び出しを確かめる。
///
/// # 契約
/// - 拒む: 今の文脈が無ければ `None`。glBegin と glEnd の間は GL_INVALID_OPERATION を、`check` の誤りはその誤りを記録して `None`
/// - 後: `check` の答え @test(sake::guests gldib::the_default_host_matches_windows)
/// - 変える: ctx
pub(super) fn checked<T>(ctx: &mut Ctx<'_, '_, Opengl32>, check: impl FnOnce(&Context) -> Result<T, GlError>) -> Option<T> {
    ask(ctx, |context| {
        context.outside()?;
        check(context)
    })
}

/// 触れ方 `touch` で、面の下から数えた行のうち描く先から読む行と、描く先へ書く行。
///
/// # 契約
/// - 後: 前の面に触れないなら空。書く行は、はさみの内側 @test(sake::guests gldib::the_default_host_matches_windows)
fn rows(context: &Context, frame: &Frame, touch: Touch) -> (Range<u32>, Range<u32>) {
    let groups = &context.groups;
    let inside = writable(frame, groups);
    let written = if touch != Touch::Read && planes(frame.format(), groups.color.draw).contains(&Plane::Front) { inside.bottom..inside.top } else { 0..0 };
    let whole = touch != Touch::Draw && read_plane(groups.read) == Plane::Front;
    (if whole { 0..frame.bounds().top } else { written.clone() }, written)
}

/// 今の文脈の描く先の面を、DC の今の大きさと画素の置き方に合わせる。
///
/// # 契約
/// - 拒む: 今の文脈が無ければ `None`
/// - 後: 今の文脈を付けた DC と描く先。大きさは変わりうるので、面を使う前に毎回合わせる @test(sake::guests glshare::the_default_host_matches_windows)
/// - 変える: ctx
pub(super) fn fitted(ctx: &mut Ctx<'_, '_, Opengl32>) -> Option<(Hgdi, Target)> {
    let thread = ctx.thread();
    let (dc, target, number) = ctx.dll().aimed(thread)?;
    // ウィンドウの全体の DC は文脈に付けられない (wglMakeCurrent が止める) ので、大きさを合わせる先にならない。
    match needs::target(ctx, dc) {
        Ok(Aim::Live { size, .. }) => ctx.dll_mut().fit(target, number, size),
        Ok(Aim::Ended | Aim::NotDc) | Err(needs::WholeWindow) => {}
    }
    let cells = needs::cells(ctx, dc, number.format());
    ctx.dll_mut().stage(thread)?.frame.dress(cells);
    Some((dc, target))
}

/// 描く先 `target` の前の面の、下から数えた行 `rows` を、DC `dc` の描く先の画素にする。描く先に無い行 (見えていないウィンドウ) は 0 と読める。
///
/// # 契約
/// - 拒む: 描く先の画素を読めなければ `End`
/// - 後: 前の面の行が描く先の行と同じになる @test(sake::guests gldib::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, &str, (Hgdi, Target), &Range<u32>) -> Result<(), End>)]
fn load(ctx: &mut Ctx<'_, '_, Opengl32>, api: &'static str, (dc, target): (Hgdi, Target), rows: &Range<u32>) -> Result<(), End> {
    let held = if rows.is_empty() { Vec::new() } else { needs::target_rows(ctx, api, dc, rows.clone())? };
    let Some(frame) = ctx.dll_mut().surface_mut(target) else { return Ok(()) };
    for (y, row) in rows.clone().zip(held.into_iter().map(Some).chain(core::iter::repeat(None))) {
        let line = frame.line_mut(Plane::Front, y);
        match row {
            Some(row) => line.iter_mut().zip(row).for_each(|(to, from)| *to = from),
            None => line.fill(0),
        }
    }
    Ok(())
}

/// 今の文脈と、描く先の面に `draw` を行う。
///
/// # 契約
/// - 拒む: 今の文脈が無ければ `None`。描く先の画素を読み書きできなければ `End`
/// - 後: 前の面の画素を描く先から読んで `draw` を行い、書いた行を描く先へ戻した、`draw` の答え @test(sake::guests gldib::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く先を読み書きする途中で止まる
pub(super) fn on_surface<R>(ctx: &mut Ctx<'_, '_, Opengl32>, api: &'static str, touch: Touch, draw: impl FnOnce(Stage<'_>) -> R) -> Result<Option<R>, End> {
    let thread = ctx.thread();
    let Some((dc, target)) = fitted(ctx) else { return Ok(None) };
    let Some(Stage { context, frame, .. }) = ctx.dll_mut().stage(thread) else { return Ok(None) };
    let (read, written) = rows(context, frame, touch);
    load(ctx, api, (dc, target), &read)?;
    let Some(stage) = ctx.dll_mut().stage(thread) else { return Ok(None) };
    let done = draw(stage);
    show(ctx, api, (dc, target, Plane::Front), &written)?;
    Ok(Some(done))
}

/// 描く先 `target` の面 `plane` の、下から数えた行 `rows` を、DC の描く先へ書く。
///
/// # 契約
/// - 拒む: 描く先の画素を書けなければ `End`
/// - 後: 描く先の行が面の行と同じになる @test(sake::guests gldib::the_default_host_matches_windows) @test(sake::guests glshare::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, &str, (Hgdi, Target, Plane), &Range<u32>) -> Result<(), End>)]
fn show(ctx: &mut Ctx<'_, '_, Opengl32>, api: &'static str, (dc, target, plane): (Hgdi, Target, Plane), rows: &Range<u32>) -> Result<(), End> {
    let Some(frame) = ctx.dll().surface(target).filter(|_| !rows.is_empty()) else { return Ok(()) };
    let lines: Vec<_> = rows.clone().map(|y| frame.line(plane, y).to_vec()).collect();
    needs::put_target_rows(ctx, api, dc, rows.start, &lines)
}

/// DC `dc` の面 `planes` を入れ替える。答えは描く先の様子から `answer` が決める。
///
/// # 契約
/// - 拒む: `answer` の拒む DC、ウィンドウの画素を書けなければ `End`
/// - 後: 主の面を求め、裏の面があれば、裏の面がそのままウィンドウに写る。裏の面は同じまま @test(sake::guests glshare::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, &str, (Hgdi, u32), fn(Seen, u32) -> Option<Answer>) -> Result<Answer, End>)]
pub(crate) fn flip(ctx: &mut Ctx<'_, '_, Opengl32>, api: &'static str, (dc, planes): (Hgdi, u32), answer: fn(Seen, u32) -> Option<Answer>) -> Result<Answer, End> {
    let aim = needs::aim(ctx, api, dc)?;
    let seen = ctx.dll().seen(aim);
    let answer = answer(seen, planes).ok_or(unsupported(api, Opengl32Case::EndedDc))?;
    if let (Some(target), Seen::Live { chosen: Some(number), .. }, Aim::Live { size, .. }) = (seen.turned(planes), seen, aim) {
        ctx.dll_mut().fit(target, number, size);
        swap(ctx, api, (dc, target), size.1)?;
    }
    Ok(answer)
}

/// 描く先 `target` の裏の面を DC `dc` の描く先に写す。知らせた四角があれば、その中だけを写す。
///
/// # 契約
/// - 拒む: 描く先の画素を読み書きできなければ `End`
/// - 後: 知らせが無いか、どれも窓に掛からなければ全面、あれば四角の中だけが裏の面の画素になる。知らせは残らない @test(sake::guests wglext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むか書く途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, &str, (Hgdi, Target), u32) -> Result<(), End>)]
fn swap(ctx: &mut Ctx<'_, '_, Opengl32>, api: &'static str, (dc, target): (Hgdi, Target), height: u32) -> Result<(), End> {
    let hints = ctx.dll_mut().take_hints(target);
    if !hints.is_empty() {
        load(ctx, api, (dc, target), &(0..height))?;
        if let Some(rows) = ctx.dll_mut().surface_mut(target).and_then(|frame| frame.present(&hints)) {
            return show(ctx, api, (dc, target, Plane::Front), &rows);
        }
    }
    show(ctx, api, (dc, target, Plane::Back), &(0..height))
}

/// ビット `bits` の面を消す (glClear)。
///
/// # 契約
/// - 拒む: 描く先の画素を読み書きできなければ `End`
/// - 後: いつも 0。知らないビットは GL_INVALID_VALUE、他は [`Frame::clear`] @test(sake::guests gldib::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く先を読み書きする途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, u32) -> Result<Reply, End>)]
pub(super) fn clear(ctx: &mut Ctx<'_, '_, Opengl32>, bits: u32) -> Result<Reply, End> {
    if let Some(buffers) = checked(ctx, |_| Buffers::new(bits)) {
        on_surface(ctx, "glClear", Touch::Draw, |Stage { context, frame, .. }| frame.clear(&context.groups, buffers))?;
    }
    Ok(Reply::Return(0))
}

/// 累積の面の演算 `operation` を行う (glAccum)。
///
/// # 契約
/// - 拒む: 描く先の画素を読み書きできなければ `End`
/// - 後: いつも 0。知らない演算は GL_INVALID_ENUM、累積の無い形式は GL_INVALID_OPERATION、他は [`Frame::accumulate`] @test(sake::guests glshare::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く先を読み書きする途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, u32, f32) -> Result<Reply, End>)]
pub(super) fn accumulate(ctx: &mut Ctx<'_, '_, Opengl32>, operation: u32, value: f32) -> Result<Reply, End> {
    if checked(ctx, |_| Ok(())).is_some() {
        on_surface(ctx, "glAccum", Touch::Both, |Stage { context, frame, .. }| {
            if let Err(error) = frame.accumulate(&context.groups, operation, value) {
                context.record(error);
            }
        })?;
    }
    Ok(Reply::Return(0))
}

/// 面 `source` の矩形 `area` を、ラスタの位置に写す (glCopyPixels)。
///
/// # 契約
/// - 拒む: 描く先の画素を読み書きできなければ `End`
/// - 後: いつも 0。負の大きさは GL_INVALID_VALUE、知らない面は GL_INVALID_ENUM、他は [`Copy::run`] @test(sake::guests gldib::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く先を読み書きする途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, [i32; 4], u32) -> Result<Reply, End>)]
pub(super) fn copy_pixels(ctx: &mut Ctx<'_, '_, Opengl32>, area: [i32; 4], source: u32) -> Result<Reply, End> {
    if let Some(copy) = checked(ctx, |_| {
        let [x, y, width, height] = area;
        Copy::new(Point { x, y }, Size { width, height }, source)
    }) {
        on_surface(ctx, "glCopyPixels", Touch::Both, |Stage { context, shared, frame }| {
            context.settle(shared);
            copy.run(frame, &context.groups, &context.maps, context.cloth(shared).as_ref());
        })?;
    }
    Ok(Reply::Return(0))
}
