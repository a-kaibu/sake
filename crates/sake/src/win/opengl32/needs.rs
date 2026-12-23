//! opengl32 が他の DLL とプロセス全体に頼むこと。opengl32 の処理の関数が自分の状態 ([`super::Opengl32`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

use core::ops::Range;

use sake_gl::format::Format;
use sake_gl::frame::cells::Cells;
use sake_gl::frame::indexed;
use sake_gl::query::GlString;

use crate::end::End;
use crate::guest::{PageLen, Va};
use crate::win::abi::{Guest, write_bytes};
use crate::win::ctx::Ctx;
use crate::win::gdi32::surface::Depth;
use crate::win::gdi32::{Hgdi, Surface, draw};
use crate::win::kernel32::vm::Origin;
use crate::win::{Windows, state};

use super::Opengl32;
use super::formats::{Aim, Target};

/// ハンドル `dc` が何か。
///
/// # 契約
/// - 後: gdi32 の DC の表と user32 のウィンドウの表から、使える DC か、消した DC か、DC でないか @test(sake::guests wglctx::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (探すだけ)
#[flux_rs::spec(fn(&Ctx<Opengl32>, u32) -> Aim)]
pub(super) fn aim(ctx: &Ctx<'_, '_, Opengl32>, dc: u32) -> Aim {
    aim_of(ctx.view(), Hgdi(dc))
}

/// [`aim`] の中身。gdi32 の画素の形式の関数も使う。
///
/// # 契約
/// - 後: gdi32 の DC の表と user32 のウィンドウの表から、使える DC か、消した DC か、DC でないか @test(sake::guests pixopen::the_default_host_matches_windows)
pub(in crate::win) fn aim_of(win: &Windows, dc: Hgdi) -> Aim {
    let Some(held) = win.gdi32.dc_ref(dc) else {
        return if win.gdi32.is_dead_dc(dc) { Aim::Ended } else { Aim::NotDc };
    };
    match held.surface() {
        Surface::Window(hwnd) => match win.user32.window(hwnd.0) {
            Some(window) => Aim::Live { target: Target::Window(hwnd), depth: 32, size: window.client.size() },
            None => Aim::Ended,
        },
        Surface::Screen => Aim::Live { target: Target::Screen, depth: 32, size: screen_size(win) },
        Surface::Bitmap(bitmap) => {
            let depth = win.gdi32.dib_of(held).map_or(1, |dib| u32::from(dib.layout.depth().bits()));
            Aim::Live { target: Target::Memory(dc), depth, size: win.gdi32.bitmap(bitmap).map_or((1, 1), crate::win::gdi32::Bitmap::size) }
        }
    }
}

/// 形式 `format` の面の画素を、DC `dc` の描く先に置くときの値 (gdi32)。
///
/// # 契約
/// - 後: 5-6-5 の DIB はその成分、番号の形式は DC の選ぶ論理パレットの色 @test(sake::guests gldib::the_default_host_matches_windows)
pub(super) fn cells(ctx: &Ctx<'_, '_, Opengl32>, dc: Hgdi, format: Format) -> Cells {
    let gdi = &ctx.view().gdi32;
    let held = gdi.dc_ref(dc);
    let six = held.and_then(|held| gdi.dib_of(held)).is_some_and(|dib| dib.layout.depth() == Depth::Rgb565);
    let entries = held.filter(|_| indexed(format)).and_then(|held| gdi.palette(held.palette)).unwrap_or(&[]);
    let colors: Vec<_> = entries.iter().map(|entry| {
        let [red, green, blue, _] = entry.to_le_bytes();
        [red, green, blue]
    }).collect();
    Cells::new(format, six, &colors)
}

/// DC `dc` の描く先の、面の行 `rows` の画素の値 (gdi32)。
///
/// # 契約
/// - 拒む: [`draw::raw_rows`] の拒むもの
/// - 後: 行の順の、左からの画素の値。描く先の外の行は無い @test(sake::guests gldib::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: どの行でも (面の外は除く)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, &str, Hgdi, Range<u32>) -> Result<Vec<Vec<u32>>, End>)]
pub(super) fn target_rows(ctx: &mut Ctx<'_, '_, Opengl32>, api: &'static str, dc: Hgdi, rows: Range<u32>) -> Result<Vec<Vec<u32>>, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    draw::raw_rows(&mut Ctx::new(win, env, at), api, dc, rows)
}

/// DC `dc` の描く先の、面の行 `first` からの行を、画素の値 `rows` にする (gdi32)。
///
/// # 契約
/// - 拒む: [`draw::put_raw_rows`] の拒むもの
/// - 後: 面の中の行だけがその値になる @test(sake::guests gldib::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: どの行でも (面の外は除く)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, &str, Hgdi, u32, &[Vec<u32>]) -> Result<(), End>)]
pub(super) fn put_target_rows(ctx: &mut Ctx<'_, '_, Opengl32>, api: &'static str, dc: Hgdi, first: u32, rows: &[Vec<u32>]) -> Result<(), End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    draw::put_raw_rows(&mut Ctx::new(win, env, at), api, dc, first, rows)
}

/// 画面の幅と高さ。
///
/// # 契約
/// - 後: ゲストから見える画面の大きさ @test(sake::guests pixopen::the_default_host_matches_windows)
///
/// 篩型で絞らない: どの値でも (受け取って写すだけ)
#[flux_rs::spec(fn(&Windows) -> (u32, u32))]
const fn screen_size(win: &Windows) -> (u32, u32) {
    let (width, height) = win.user32.desktop.screen.size();
    (width.unsigned_abs(), height.unsigned_abs())
}

/// 文字列 `text` の、ゲストから見える番地。初めて求められたときに全ての文字列を一つの領域に置く (kernel32 の仮想メモリ)。
///
/// # 契約
/// - 拒む: 確保できないか書けなければ `End` (尽きれば `Limit`)
/// - 後: 0 で終わる文字列の番地。同じ文字列は同じ番地 @test(sake::guests glstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 確保か書く途中で止まる
pub(super) fn text_address(ctx: &mut Ctx<'_, '_, Opengl32>, text: GlString) -> Result<Va, End> {
    if ctx.dll().texts.is_empty() {
        let (win, env) = ctx.whole();
        let base = win.allocate(env, PageLen::GRANULE, Origin::GlTexts)?.map_err(End::Limit)?;
        let process = win.core.process;
        let mut at = base;
        for text in GlString::ALL {
            let bytes = [text.text().as_bytes(), &[0]].concat();
            write_bytes(process, env, at, &bytes).or_none()?.ok_or(state("確保したばかりの領域に書けない"))?;
            win.opengl32.texts.push((*text, at));
            at = u32::try_from(bytes.len()).ok().and_then(|len| at.checked_add(len)).ok_or(state("文字列の番地が 32 ビットを超える"))?;
        }
    }
    ctx.dll().texts.iter().find(|(known, _)| *known == text).map(|(_, at)| *at).ok_or(state("置いていない文字列"))
}
