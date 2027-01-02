//! opengl32 が他の DLL とプロセス全体に頼むこと。opengl32 の処理の関数が自分の状態 ([`super::Opengl32`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ。

use sake_gl::memory::Places;
use sake_num::{Absent, OrAbsent};
use sake_gdi32::Gdi;
use core::ops::Range;
use core::slice::ChunksExact;

use sake_gl::format::Format;
use sake_gl::frame::cells::Cells;
use sake_gl::frame::indexed;
use sake_gl::query::{DRIVER_EXTENSIONS, GlString};

use sake::run::OpenGl;
use sake::end::End;
use sake::guest::{PageLen, Va};
use sake::win::abi::{Guest, write_bytes};
use sake::win::ctx::Ctx;
use sake_gdi32::surface::Depth;
use sake_gdi32::{Hgdi, Surface, draw};
use sake::win::kernel32::vm::Origin;
use sake::win::state;
use sake_user32::desk::Desk;

use super::Opengl32;
use sake_gl::surface::{DcHandle, WindowHandle};

use sake_gl::surface::{Aim, Target};

/// 枠を含むウィンドウの全体の DC (GetWindowDC)。OpenGL がこの DC に描くときの原点と大きさは実機で測っていない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct WholeWindow;

/// ハンドル `dc` が何か。
///
/// # 契約
/// - 拒む: ウィンドウの全体の DC は [`WholeWindow`]
/// - 後: gdi32 の DC の表と user32 のウィンドウの表から、使える DC か、消した DC か、DC でないか @test(sake::guests wglctx::the_default_host_matches_windows)
pub(super) fn target(ctx: &Ctx<'_, '_, Opengl32>, dc: Hgdi) -> Result<Aim, WholeWindow> {
    let desk = ctx.under();
    let Some(held) = desk.gdi.dc_ref(dc) else {
        return Ok(if desk.gdi.is_dead_dc(dc) { Aim::Ended } else { Aim::NotDc });
    };
    Ok(match held.surface() {
        Surface::Window(hwnd) => match desk.user.window(hwnd.0) {
            Some(window) => Aim::Live { target: Target::Window(WindowHandle(hwnd.0)), depth: 32, size: window.client().size() },
            None => Aim::Ended,
        },
        Surface::Frame(_) => return Err(WholeWindow),
        Surface::Screen => Aim::Live { target: Target::Screen, depth: 32, size: screen_size(desk) },
        Surface::Bitmap(bitmap) => {
            let depth = desk.gdi.dib_of(held).map(|dib| u32::from(dib.layout.depth().bits())).absent(Absent::NotFound, 1);
            Aim::Live { target: Target::Memory(DcHandle(dc.0)), depth, size: desk.gdi.bitmap(bitmap).map(sake_gdi32::Bitmap::size).absent(Absent::NotFound, sake_geom::Size { width: 1, height: 1 }) }
        }
    })
}

/// 形式 `format` の面の画素を、DC `dc` の描く先に置くときの値 (gdi32)。
///
/// # 契約
/// - 後: 5-6-5 の DIB はその成分、番号の形式は DC の選ぶ論理パレットの色 @test(sake::guests gldib::the_default_host_matches_windows)
pub(super) fn cells(ctx: &Ctx<'_, '_, Opengl32>, dc: Hgdi, format: Format) -> Cells {
    let gdi = &ctx.under().gdi;
    let held = gdi.dc_ref(dc);
    let six = held.and_then(|held| gdi.dib_of(held)).is_some_and(|dib| dib.layout.depth() == Depth::Rgb565);
    let entries = held.filter(|_| indexed(format)).and_then(|held| gdi.palette(held.palette)).absent(Absent::NotFound, &[]);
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
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, &str, Hgdi, Range<u32>) -> Result<Vec<Vec<u32>>, End>)]
pub(super) fn target_rows(ctx: &mut Ctx<'_, '_, Opengl32>, api: &'static str, dc: Hgdi, rows: Range<u32>) -> Result<Vec<Vec<u32>>, End> {
    draw::raw_rows(&mut ctx.on::<Gdi>(), api, dc, rows)
}

/// DC `dc` の描く先の、面の行 `first` からの行を、画素の値 `rows` にする (gdi32)。
///
/// # 契約
/// - 拒む: [`draw::put_raw_rows`] の拒むもの
/// - 後: 面の中の行だけがその値になる @test(sake::guests gldib::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, &str, Hgdi, u32, ChunksExact<u32>) -> Result<(), End>)]
pub(super) fn put_target_rows(ctx: &mut Ctx<'_, '_, Opengl32>, api: &'static str, dc: Hgdi, first: u32, rows: ChunksExact<'_, u32>) -> Result<(), End> {
    draw::put_raw_rows(&mut ctx.on::<Gdi>(), api, dc, first, rows)
}

/// 画面の幅と高さ。
///
/// # 契約
/// - 後: ゲストから見える画面の大きさ @test(sake::guests pixopen::the_default_host_matches_windows)
const fn screen_size(desk: &Desk) -> sake_geom::Size<u32> {
    let sake_geom::Size { width, height } = desk.gdi.windows.screen().size();
    sake_geom::Size { width: width.unsigned_abs(), height: height.unsigned_abs() }
}

/// 文字列 `strings` を、順に一つの新しい領域 (kernel32 の仮想メモリ) に置いて、番地を返す。
///
/// # 契約
/// - 拒む: 確保できないか書けなければ `End` (尽きれば `Limit`)
/// - 後: 名前ごとの番地 @test(sake::guests glstate::the_default_host_matches_windows) @test(sake::guests glumatrix::the_default_host_matches_windows)
pub(super) fn place_strings<K>(ctx: &mut Ctx<'_, '_, Opengl32>, strings: impl Iterator<Item = (K, Vec<u8>)>) -> Result<Vec<(K, Va)>, End> {
    let process = ctx.process();
    let (win, env) = ctx.whole();
    let mut at = win.allocate(env, PageLen::GRANULE, Origin::GlTexts)?.map_err(End::Limit)?;
    let mut placed = Vec::new();
    for (name, bytes) in strings {
        write_bytes(process, env, at, &bytes).or_none()?.ok_or(state("確保したばかりの領域に書けない"))?;
        placed.push((name, at));
        at = u32::try_from(bytes.len()).ok().and_then(|len| Places::bytes(at.get()).checked(len).map(Va::new)).ok_or(state("文字列の番地が 32 ビットを超える"))?;
    }
    Ok(placed)
}

/// 版 `driver` の OpenGL の文字列。
///
/// # 契約
/// - 後: GDI Generic は測った 1.1 の文字列。ドライバーのある機械は版が 2.1 で、バッファ オブジェクトの拡張を足す @test(sake::guests glstate::the_default_host_matches_windows) @test(sake::guests gl2buffer::the_default_host_matches_windows)
const fn worded(text: GlString, driver: OpenGl) -> &'static str {
    match (driver, text) {
        (OpenGl::Driver, GlString::Version) => "2.1.0",
        (OpenGl::Driver, GlString::Extensions) => DRIVER_EXTENSIONS,
        (OpenGl::Driver | OpenGl::Generic, _) => text.text(),
    }
}

/// 文字列 `text` の、ゲストから見える番地。初めて求められたときに全ての文字列を一つの領域に置く (kernel32 の仮想メモリ)。
///
/// # 契約
/// - 拒む: 確保できないか書けなければ `End` (尽きれば `Limit`)
/// - 後: 0 で終わる文字列の番地。同じ文字列は同じ番地 @test(sake::guests glstate::the_default_host_matches_windows)
pub(super) fn text_address(ctx: &mut Ctx<'_, '_, Opengl32>, text: GlString) -> Result<Va, End> {
    if ctx.dll().texts.is_empty() {
        let driver = ctx.core().opengl;
        let strings = GlString::ALL.iter().map(|text| (*text, [worded(*text, driver).as_bytes(), &[0]].concat()));
        let placed = place_strings(ctx, strings)?;
        ctx.dll_mut().texts = placed;
    }
    ctx.dll().texts.iter().find(|(known, _)| *known == text).map(|(_, at)| *at).ok_or(state("置いていない文字列"))
}

/// 拡張の名前 `index` 番目の、ゲストから見える番地。初めて求められたときに全ての名前を一つの領域に置く。
///
/// # 契約
/// - 拒む: 確保できないか書けなければ `End` (尽きれば `Limit`)、番号の外は `End`
/// - 後: 0 で終わる名前の番地 @test(sake::guests gl2later::the_default_host_matches_windows)
pub(super) fn extension_address(ctx: &mut Ctx<'_, '_, Opengl32>, index: u32) -> Result<Va, End> {
    if ctx.dll().extensions.is_empty() {
        let names = DRIVER_EXTENSIONS.split(' ').map(|name| ((), [name.as_bytes(), &[0]].concat()));
        let placed = place_strings(ctx, names)?;
        ctx.dll_mut().extensions = placed.into_iter().map(|((), at)| at).collect();
    }
    let held = usize::try_from(index).ok().and_then(|index| ctx.dll().extensions.get(index).copied());
    held.ok_or(state("置いていない拡張の名前"))
}
