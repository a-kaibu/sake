//! 面に描く関数の道 (今の文脈と面を引き、前の面の画素を描く先と出し入れする) と、ゲストのメモリの画像の要らない関数。

use core::ops::Range;

use sake_gl::context::Context;
use sake_gl::error::GlError;
use sake_gl::frame::clear::Buffers;
use sake_gl::frame::copy::Copy;
use sake_gl::frame::pen::writable;
use sake_gl::frame::{Frame, Plane, planes, read_plane};

use crate::end::End;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Opengl32Case;
use crate::win::ctx::Ctx;
use crate::win::gdi32::Hgdi;

use super::formats::{Aim, Answer, Target};
use super::query::ask;
use super::seen::Seen;
use super::{Opengl32, needs};

/// 面を消す関数と、面の中で写す関数。
pub static APIS: [Api; 3] = [
    api!(Opengl32, "glAccum", gl_accum),
    api!(Opengl32, "glClear", gl_clear),
    api!(Opengl32, "glCopyPixels", gl_copy_pixels),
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
///
/// 篩型で絞らない: 行は面の中のもの
#[flux_rs::spec(fn(&Context, &Frame, Touch) -> (Range<u32>, Range<u32>))]
fn rows(context: &Context, frame: &Frame, touch: Touch) -> (Range<u32>, Range<u32>) {
    let groups = &context.groups;
    let inside = writable(frame, groups);
    let written = if touch != Touch::Read && planes(frame.format(), groups.color.draw).contains(&Plane::Front) { inside.bottom..inside.top } else { 0..0 };
    let whole = touch != Touch::Draw && read_plane(groups.read) == Plane::Front;
    (if whole { 0..frame.bounds().top } else { written.clone() }, written)
}

/// 今の文脈と、描く先の面に `draw` を行う。
///
/// # 契約
/// - 拒む: 今の文脈が無ければ `None`。描く先の画素を読み書きできなければ `End`
/// - 後: 前の面の画素を描く先から読んで `draw` を行い、書いた行を描く先へ戻した、`draw` の答え @test(sake::guests gldib::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く先を読み書きする途中で止まる
pub(super) fn on_surface<R>(ctx: &mut Ctx<'_, '_, Opengl32>, api: &'static str, touch: Touch, draw: impl FnOnce(&mut Context, &mut Frame) -> R) -> Result<Option<R>, End> {
    let thread = ctx.thread();
    let Some((dc, target, number)) = ctx.dll().aimed(thread) else { return Ok(None) };
    // ウィンドウの大きさは変わりうるので、描くたびに面を合わせる。
    if let Aim::Live { size, .. } = needs::aim(ctx, dc.0) {
        ctx.dll_mut().fit(target, number, size);
    }
    let Some((context, frame)) = ctx.dll_mut().stage(thread) else { return Ok(None) };
    let height = frame.bounds().top;
    let (read, written) = rows(context, frame, touch);
    let held = if read.is_empty() { Vec::new() } else { needs::target_rows(ctx, api, dc, flipped(&read, height))? };
    let Some((context, frame)) = ctx.dll_mut().stage(thread) else { return Ok(None) };
    for (y, row) in read.rev().zip(&held) {
        frame.line_mut(Plane::Front, y).iter_mut().zip(row).for_each(|(to, from)| *to = *from);
    }
    let done = draw(context, frame);
    show(ctx, api, (dc, target, Plane::Front), &written)?;
    Ok(Some(done))
}

/// 下から数えた行の続き `rows` を、高さ `height` の面の上から数えた行にする。
///
/// # 契約
/// - 後: 同じ行の続き @test(sake::guests gldib::the_default_host_matches_windows)
///
/// 篩型で絞らない: 行は面の中のもの
#[flux_rs::spec(fn(&Range<u32>, u32) -> Range<u32>)]
const fn flipped(rows: &Range<u32>, height: u32) -> Range<u32> {
    height.saturating_sub(rows.end)..height.saturating_sub(rows.start)
}

/// 描く先 `target` の面 `plane` の、下から数えた行 `rows` を、DC の描く先へ書く。
///
/// # 契約
/// - 拒む: 描く先の画素を書けなければ `End`
/// - 後: 描く先の行が面の行と同じになる @test(sake::guests gldib::the_default_host_matches_windows) @test(sake::guests glshare::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 行は面の中のもの
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, &str, (Hgdi, Target, Plane), &Range<u32>) -> Result<(), End>)]
fn show(ctx: &mut Ctx<'_, '_, Opengl32>, api: &'static str, (dc, target, plane): (Hgdi, Target, Plane), rows: &Range<u32>) -> Result<(), End> {
    let Some(frame) = ctx.dll().surface(target).filter(|_| !rows.is_empty()) else { return Ok(()) };
    let top = flipped(rows, frame.bounds().top).start;
    let lines: Vec<_> = rows.clone().rev().map(|y| frame.line(plane, y).to_vec()).collect();
    needs::put_target_rows(ctx, api, dc, top, &lines)
}

/// DC `dc` の面 `planes` を入れ替える。答えは描く先の様子から `answer` が決める。
///
/// # 契約
/// - 拒む: `answer` の拒む DC、ウィンドウの画素を書けなければ `End`
/// - 後: 主の面を求め、裏の面があれば、裏の面がそのままウィンドウに写る。裏の面は同じまま @test(sake::guests glshare::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, &str, (u32, u32), fn(Seen, u32) -> Option<Answer>) -> Result<Answer, End>)]
pub(in crate::win) fn swap(ctx: &mut Ctx<'_, '_, Opengl32>, api: &'static str, (dc, planes): (u32, u32), answer: fn(Seen, u32) -> Option<Answer>) -> Result<Answer, End> {
    let aim = needs::aim(ctx, dc);
    let seen = ctx.dll().seen(aim);
    let answer = answer(seen, planes).ok_or(unsupported(api, Opengl32Case::EndedDc))?;
    if let (Some(target), Seen::Live { chosen: Some(number), .. }, Aim::Live { size, .. }) = (seen.turned(planes), seen, aim) {
        ctx.dll_mut().fit(target, number, size);
        show(ctx, api, (Hgdi(dc), target, Plane::Back), &(0..size.1))?;
    }
    Ok(answer)
}

/// # 契約
/// - 拒む: 描く先の画素を読み書きできなければ `End`
/// - 後: いつも 0。知らないビットは GL_INVALID_VALUE、他は [`Frame::clear`] @test(sake::guests gldib::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く先を読み書きする途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (u32,)) -> Result<Reply, End>)]
fn gl_clear(ctx: &mut Ctx<'_, '_, Opengl32>, (bits,): (u32,)) -> Result<Reply, End> {
    if let Some(buffers) = checked(ctx, |_| Buffers::new(bits)) {
        on_surface(ctx, "glClear", Touch::Draw, |context, frame| frame.clear(&context.groups, buffers))?;
    }
    Ok(Reply::Return(0))
}

/// # 契約
/// - 拒む: 描く先の画素を読み書きできなければ `End`
/// - 後: いつも 0。知らない演算は GL_INVALID_ENUM、累積の無い形式は GL_INVALID_OPERATION、他は [`Frame::accumulate`] @test(sake::guests gldib::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く先を読み書きする途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (u32, f32)) -> Result<Reply, End>)]
fn gl_accum(ctx: &mut Ctx<'_, '_, Opengl32>, (operation, value): (u32, f32)) -> Result<Reply, End> {
    if checked(ctx, |_| Ok(())).is_some() {
        on_surface(ctx, "glAccum", Touch::Both, |context, frame| {
            if let Err(error) = frame.accumulate(&context.groups, operation, value) {
                context.record(error);
            }
        })?;
    }
    Ok(Reply::Return(0))
}

/// # 契約
/// - 拒む: 描く先の画素を読み書きできなければ `End`
/// - 後: いつも 0。負の大きさは GL_INVALID_VALUE、知らない面は GL_INVALID_ENUM、他は [`Copy::run`] @test(sake::guests gldib::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く先を読み書きする途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (i32, i32, i32, i32, u32)) -> Result<Reply, End>)]
fn gl_copy_pixels(ctx: &mut Ctx<'_, '_, Opengl32>, (x, y, width, height, source): (i32, i32, i32, i32, u32)) -> Result<Reply, End> {
    if let Some(copy) = checked(ctx, |_| Copy::new([x, y, width, height], source)) {
        on_surface(ctx, "glCopyPixels", Touch::Both, |context, frame| copy.run(frame, &context.groups, &context.maps))?;
    }
    Ok(Reply::Return(0))
}
