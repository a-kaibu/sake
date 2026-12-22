//! 描く先ごとの画素の形式。gdi32 の ChoosePixelFormat などと opengl32 の wglChoosePixelFormat などが、同じ規則で答える。
//!
//! 全て Windows 実機 (guest/pixopen.golden・guest/pixfmt.golden・guest/wglctx.golden) で測った。docs/measured/opengl32.md。

use sake_gl::format::{Buffers, COUNT, DESCRIPTOR_LEN, Number, Wanted};

use crate::end::End;
use crate::guest::Va;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Opengl32Case;
use crate::win::ctx::{Ctx, SetsLastError};
use crate::win::error::WinError;
use crate::win::gdi32::Hgdi;
use crate::win::user32::Hwnd;
use crate::win::{Reply, state};

use super::{INVALID_PIXEL_FORMAT, Opengl32, needs};

/// 画素の形式の関数。
pub static APIS: [Api; 6] = [
    api!(Opengl32, "wglChoosePixelFormat", wgl_choose_pixel_format),
    api!(Opengl32, "wglDescribePixelFormat", wgl_describe_pixel_format),
    api!(Opengl32, "wglGetPixelFormat", wgl_get_pixel_format),
    api!(Opengl32, "wglSetPixelFormat", wgl_set_pixel_format),
    api!(Opengl32, "wglSwapBuffers", wgl_swap_buffers),
    api!(Opengl32, "wglSwapMultipleBuffers", wgl_swap_multiple_buffers),
];

/// ウィンドウに描けない形式をウィンドウに選んだ (ERROR_INVALID_FLAGS)。
const WINDOW_REFUSED: WinError = WinError::INVALID_FLAGS;
/// 消した DC の形式を調べた (ERROR_NOT_SUPPORTED)。
const NOT_SUPPORTED: WinError = WinError::code::<50>();

/// 描く先。形式は、ウィンドウならウィンドウごと、メモリ DC なら DC ごと (選ぶビットマップを替えても残る) に覚える。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::win) enum Target {
    /// ウィンドウ。
    Window(Hwnd),
    /// メモリ DC。
    Memory(Hgdi),
    /// 画面。
    Screen,
}

/// 渡された DC が何か。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Aim {
    /// 使える DC。`depth` はメモリ DC の DIB の色のビット数 (DIB でなければ 1)、`size` は描く先の幅と高さ。
    Live { target: Target, depth: u32, size: (u32, u32) },
    /// DeleteDC で消した DC か、破棄したウィンドウの DC。
    Ended,
    /// DC でないハンドル (NULL も)。
    NotDc,
}

/// 関数の値と最後のエラー (`None` なら変えない)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) struct Answer {
    /// 関数の値。
    pub(in crate::win) value: u32,
    /// 最後のエラー。
    pub(in crate::win) error: Option<WinError>,
}

impl Answer {
    /// 最後のエラーを変えずに `value` を返す答え。
    ///
    /// # 契約
    /// - 後: 値は `value`、エラーは `None` @test(sake::guests pixopen::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどの値でも (写すだけ)
    #[flux_rs::spec(fn(u32) -> Answer)]
    pub(in crate::win) const fn quiet(value: u32) -> Answer {
        Answer { value, error: None }
    }

    /// 最後のエラーを `error` にして 0 を返す答え。
    ///
    /// # 契約
    /// - 後: 値は 0、エラーは `error` @test(sake::guests pixopen::the_default_host_matches_windows)
    pub(in crate::win) const fn fail(error: WinError) -> Answer {
        Answer { value: 0, error: Some(error) }
    }

    /// 答えを呼び出したスレッドの最後のエラーと関数の値にする。
    ///
    /// # 契約
    /// - 拒む: 最後のエラーを書けなければ `End`
    /// - 後: エラーがあれば最後のエラーにし、値を返す @test(sake::guests pixopen::the_default_host_matches_windows)
    /// - 変える: ctx
    /// - 失敗: 変えうる ctx — 書く途中で止まる
    pub(in crate::win) fn reply<D: SetsLastError>(self, ctx: &mut Ctx<'_, '_, D>) -> Result<Reply, End> {
        match self.error {
            Some(error) => ctx.fail(error, self.value),
            None => Ok(Reply::Return(self.value)),
        }
    }
}

impl Opengl32 {
    /// 形式の並びを初めて使うときの、成功の答えの最後のエラー (並びを作る途中のエラーが残る)。
    ///
    /// # 契約
    /// - 拒む: 二度目からは `None`
    /// - 後: opengl32 を読み込んでから初めてなら ERROR_INVALID_PARAMETER @test(sake::guests pixopen::the_default_host_matches_windows)
    /// - 変える: self
    const fn first_use(&mut self) -> Option<WinError> {
        if core::mem::replace(&mut self.listed, true) { None } else { Some(WinError::INVALID_PARAMETER) }
    }

    /// 描く先 `target` に選んだ形式。
    ///
    /// # 契約
    /// - 拒む: 選んでいなければ `None`
    /// - 後: [`Opengl32::set`] で選んだ形式 @test(sake::guests pixopen::the_default_host_matches_windows)
    pub(in crate::win) fn chosen(&self, target: Target) -> Option<Number> {
        self.formats.get(&target).copied()
    }

    /// 形式の番号 `index` を調べる (DescribePixelFormat)。答えと、入れ物に書くバイト。
    ///
    /// # 契約
    /// - 後: 形式の数と、大きさが 40 以上なら書く 40 バイト。大きさ 0 は書かない。入れ物が無ければ番号を見ずに形式の数。DC でなければ ERROR_INVALID_HANDLE、消した DC は ERROR_NOT_SUPPORTED、番号の外と 1 から 39 の大きさは ERROR_INVALID_PARAMETER で 0 @test(sake::guests pixopen::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: ゲストの渡すどの値でも (範囲の外は 0 で答える)
    #[flux_rs::spec(fn(&mut Self, Aim, u32, u32, bool) -> (Answer, Option<[u8; _]>))]
    pub(in crate::win) const fn describe(&mut self, aim: Aim, index: u32, size: u32, out: bool) -> (Answer, Option<[u8; DESCRIPTOR_LEN]>) {
        match aim {
            Aim::NotDc => return (Answer::fail(WinError::INVALID_HANDLE), None),
            Aim::Ended => return (Answer::fail(NOT_SUPPORTED), None),
            Aim::Live { .. } => {}
        }
        let counted = Answer { value: COUNT, error: self.first_use() };
        if !out {
            return (counted, None);
        }
        match Number::new(index) {
            Some(number) if size >= DESCRIPTOR_BYTES => (counted, Some(number.format().descriptor())),
            Some(_) if size == 0 => (counted, None),
            Some(_) | None => (Answer::fail(WinError::INVALID_PARAMETER), None),
        }
    }

    /// 求め `wanted` に最も近い形式を選ぶ (ChoosePixelFormat)。
    ///
    /// # 契約
    /// - 拒む: 消した DC は測っていないので `End`
    /// - 後: 形式の番号。DC でなければ 0 と ERROR_INVALID_HANDLE @test(sake::guests pixfmt::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    pub(in crate::win) fn choose(&mut self, api: &'static str, aim: Aim, wanted: Wanted) -> Result<Answer, End> {
        match aim {
            Aim::NotDc => Ok(Answer::fail(WinError::INVALID_HANDLE)),
            Aim::Ended => Err(unsupported(api, Opengl32Case::EndedDc)),
            Aim::Live { .. } => Ok(Answer { value: wanted.choose().get(), error: self.first_use() }),
        }
    }

    /// 描く先の形式を選ぶ (SetPixelFormat)。一つの描く先には一度だけ選べる。
    ///
    /// # 契約
    /// - 拒む: 消した DC は測っていないので `End`
    /// - 後: 選べたら 1 で、[`Opengl32::chosen`] がその形式。同じ形式をもう一度選んでも 1。DC でなければ ERROR_INVALID_HANDLE、番号の外は ERROR_INVALID_PARAMETER、違う形式を選んだ後は ERROR_INVALID_PIXEL_FORMAT、ウィンドウに描けない形式は ERROR_INVALID_FLAGS、色のビット数の違うビットマップは ERROR_INVALID_FUNCTION で 0。ビットマップに描けない形式は最後のエラーを変えずに 0 @test(sake::guests pixopen::the_default_host_matches_windows) @test(sake::guests pixfmt::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: ゲストの渡すどの番号でも (範囲の外は 0 で答える)
    #[flux_rs::spec(fn(&mut Self, &str, Aim, u32) -> Result<Answer, End>)]
    pub(in crate::win) fn set(&mut self, api: &'static str, aim: Aim, index: u32) -> Result<Answer, End> {
        let (target, depth) = match aim {
            Aim::NotDc => return Ok(Answer::fail(WinError::INVALID_HANDLE)),
            Aim::Ended => return Err(unsupported(api, Opengl32Case::EndedDc)),
            Aim::Live { target, depth, .. } => (target, depth),
        };
        let error = self.first_use();
        let Some(number) = Number::new(index) else { return Ok(Answer::fail(WinError::INVALID_PARAMETER)) };
        if let Some(chosen) = self.chosen(target) {
            return Ok(if chosen == number { Answer { value: 1, error } } else { Answer::fail(INVALID_PIXEL_FORMAT) });
        }
        let format = number.format();
        match target {
            Target::Window(_) | Target::Screen if !format.draws_to_window() => return Ok(Answer::fail(WINDOW_REFUSED)),
            Target::Memory(_) if !format.draws_to_bitmap() => return Ok(Answer { value: 0, error }),
            Target::Memory(_) if u32::from(format.color.bits()) != depth => return Ok(Answer::fail(WinError::INVALID_FUNCTION)),
            Target::Window(_) | Target::Screen | Target::Memory(_) => {}
        }
        self.formats.insert(target, number);
        Ok(Answer { value: 1, error })
    }

    /// 裏の面を表の面へ出せるか。二枚の面を持つのは、文脈を今のものにしたことのあるウィンドウだけ。
    ///
    /// # 契約
    /// - 後: 二枚の面の形式で、面を作ってあれば真 @test(sake::guests pixopen::the_default_host_matches_windows) @test(sake::guests wglctx::the_default_host_matches_windows)
    fn has_back(&self, target: Target, number: Number) -> bool {
        number.format().buffers == Buffers::Double && self.surfaces.contains(&target)
    }

    /// 表と裏の面を入れ替える (SwapBuffers)。
    ///
    /// # 契約
    /// - 拒む: 消した DC は測っていないので `End`
    /// - 後: メモリ DC は 1、裏の面のあるウィンドウは入れ替えて 1、無いウィンドウは 0。形式を選んでいないウィンドウと DC でないハンドルは 0 と ERROR_INVALID_HANDLE @test(sake::guests pixopen::the_default_host_matches_windows) @test(sake::guests wglctx::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    pub(in crate::win) fn swap(&self, api: &'static str, aim: Aim) -> Result<Answer, End> {
        let target = match aim {
            Aim::NotDc => return Ok(Answer::fail(WinError::INVALID_HANDLE)),
            Aim::Ended => return Err(unsupported(api, Opengl32Case::EndedDc)),
            Aim::Live { target, .. } => target,
        };
        Ok(match (target, self.chosen(target)) {
            (Target::Memory(_), _) => Answer::quiet(1),
            (Target::Window(_) | Target::Screen, Some(number)) => Answer::quiet(u32::from(self.has_back(target, number))),
            (Target::Window(_) | Target::Screen, None) => Answer::fail(WinError::INVALID_HANDLE),
        })
    }

    /// 重ねの面 `planes` の入れ替え (wglSwapLayerBuffers)。重ねの面は無いので、主の面を求めなければ何もしない。
    ///
    /// # 契約
    /// - 拒む: 消した DC は測っていないので `End`
    /// - 後: 主の面 (1 のビット) を求めなければ 1、求めれば [`Opengl32::swap`] の値。形式を選んでいなければ (メモリ DC も DC でないハンドルも) 最後のエラーを変えずに 0 @test(sake::guests wglctx::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: ゲストの渡すどのビットでも (主の面だけを見る)
    #[flux_rs::spec(fn(&Self, &str, Aim, u32) -> Result<Answer, End>)]
    pub(super) fn swap_layers(&self, api: &'static str, aim: Aim, planes: u32) -> Result<Answer, End> {
        match aim {
            Aim::Live { target, .. } if self.chosen(target).is_some() => {
                if planes & MAIN_PLANE == 0 { Ok(Answer::quiet(1)) } else { self.swap(api, aim) }
            }
            Aim::Live { .. } | Aim::NotDc => Ok(Answer::quiet(0)),
            Aim::Ended => Err(unsupported(api, Opengl32Case::EndedDc)),
        }
    }

    /// wglSwapMultipleBuffers の一つの DC の入れ替え。
    ///
    /// # 契約
    /// - 拒む: 消した DC は測っていないので `End`
    /// - 後: メモリ DC は 1、形式を選んだウィンドウは [`Opengl32::swap_layers`] の値、選んでいなければ 0。DC でないハンドルは 0 と ERROR_INVALID_HANDLE @test(sake::guests wglctx::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: ゲストの渡すどのビットでも (主の面だけを見る)
    #[flux_rs::spec(fn(&Self, &str, Aim, u32) -> Result<Answer, End>)]
    fn swap_one(&self, api: &'static str, aim: Aim, planes: u32) -> Result<Answer, End> {
        match aim {
            Aim::Live { target: Target::Memory(_), .. } => Ok(Answer::quiet(1)),
            Aim::NotDc => Ok(Answer::fail(WinError::INVALID_HANDLE)),
            Aim::Live { .. } | Aim::Ended => self.swap_layers(api, aim, planes),
        }
    }
}

/// PIXELFORMATDESCRIPTOR の大きさ。
const DESCRIPTOR_BYTES: u32 = 40;
const _: () = assert!(DESCRIPTOR_LEN == 40, "DESCRIPTOR_BYTES と同じ大きさ");
/// WGL_SWAP_MAIN_PLANE。
const MAIN_PLANE: u32 = 1;
/// wglSwapMultipleBuffers が一度に受け付ける数 (WGL_SWAPMULTIPLE_MAX)。
const MOST_SWAPS: u32 = 16;

/// # 契約
/// - 拒む: 消した DC なら `End`。読めない求めは access violation
/// - 後: [`Opengl32::choose`] の答え @test(sake::guests wglctx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (u32, Va)) -> Result<Reply, End>)]
fn wgl_choose_pixel_format(ctx: &mut Ctx<'_, '_, Opengl32>, (dc, wanted): (u32, Va)) -> Result<Reply, End> {
    let aim = needs::aim(ctx, dc);
    if aim == Aim::NotDc {
        return Answer::fail(WinError::INVALID_HANDLE).reply(ctx);
    }
    let bytes = match ctx.read_or_raise::<[u8; DESCRIPTOR_LEN]>(wanted)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    ctx.dll_mut().choose("wglChoosePixelFormat", aim, Wanted::read(&bytes))?.reply(ctx)
}

/// # 契約
/// - 拒む: 書けない入れ物は access violation
/// - 後: [`Opengl32::describe`] の答えで、書くバイトがあれば入れ物に書く @test(sake::guests wglctx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 入れ物か最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (u32, u32, u32, Va)) -> Result<Reply, End>)]
fn wgl_describe_pixel_format(ctx: &mut Ctx<'_, '_, Opengl32>, (dc, index, size, out): (u32, u32, u32, Va)) -> Result<Reply, End> {
    let aim = needs::aim(ctx, dc);
    let (answer, bytes) = ctx.dll_mut().describe(aim, index, size, out.get() != 0);
    if let Some(bytes) = bytes
        && let Err(reply) = ctx.write_or_raise(out, &bytes)?
    {
        return Ok(reply);
    }
    answer.reply(ctx)
}

/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 選んだ形式。選んでいないか DC でなければ 0 と ERROR_INVALID_PIXEL_FORMAT @test(sake::guests wglctx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (u32,)) -> Result<Reply, End>)]
fn wgl_get_pixel_format(ctx: &mut Ctx<'_, '_, Opengl32>, (dc,): (u32,)) -> Result<Reply, End> {
    match needs::aim(ctx, dc) {
        Aim::Live { target, .. } if let Some(number) = ctx.dll().chosen(target) => Ok(Reply::Return(number.get())),
        Aim::Live { .. } | Aim::Ended | Aim::NotDc => ctx.fail(INVALID_PIXEL_FORMAT, 0),
    }
}

/// # 契約
/// - 拒む: 消した DC なら `End`
/// - 後: [`Opengl32::set`] の答え @test(sake::guests pixopen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn wgl_set_pixel_format(ctx: &mut Ctx<'_, '_, Opengl32>, (dc, index, _wanted): (u32, u32, u32)) -> Result<Reply, End> {
    let aim = needs::aim(ctx, dc);
    ctx.dll_mut().set("wglSetPixelFormat", aim, index)?.reply(ctx)
}

/// # 契約
/// - 拒む: 消した DC なら `End`
/// - 後: [`Opengl32::swap`] の答え @test(sake::guests wglctx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (u32,)) -> Result<Reply, End>)]
fn wgl_swap_buffers(ctx: &mut Ctx<'_, '_, Opengl32>, (dc,): (u32,)) -> Result<Reply, End> {
    let aim = needs::aim(ctx, dc);
    ctx.dll().swap("wglSwapBuffers", aim)?.reply(ctx)
}

/// # 契約
/// - 拒む: 消した DC なら `End`。読めない並びは access violation
/// - 後: 並びの DC とビットの組ごとに [`Opengl32::swap_one`] を行い、値を下から順のビットにして返す。16 を超える数は 0 と ERROR_INVALID_FUNCTION @test(sake::guests wglctx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (u32, Va)) -> Result<Reply, End>)]
fn wgl_swap_multiple_buffers(ctx: &mut Ctx<'_, '_, Opengl32>, (count, swaps): (u32, Va)) -> Result<Reply, End> {
    if count > MOST_SWAPS {
        return ctx.fail(WinError::INVALID_FUNCTION, 0);
    }
    let mut done = 0u32;
    let at = ctx.at();
    for index in 0..count {
        let from = index.checked_mul(8).and_then(|offset| swaps.checked_add(offset)).ok_or(state("入れ替えの並びの番地"))?;
        let [dc, planes] = match abi::read_value::<[u32; 2]>(ctx.process(), ctx.env(), from).or_raise(at)? {
            Ok(pair) => pair,
            Err(reply) => return Ok(reply),
        };
        let aim = needs::aim(ctx, dc);
        let answer = ctx.dll().swap_one("wglSwapMultipleBuffers", aim, planes)?;
        if let Some(error) = answer.error {
            ctx.set_last_error(error)?;
        }
        done |= answer.value.checked_shl(index).unwrap_or(0);
    }
    Ok(Reply::Return(done))
}
