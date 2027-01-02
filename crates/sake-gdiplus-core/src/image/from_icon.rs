//! アイコンから作る絵 (guest/gdiphic.golden)。画素はアイコンを読み直して写す。

use sake_core::end::Case;
use sake_gdiplus_rules::brush::Image;
use sake_gdiplus_rules::pixel::format::PixelFormat;
use sake_gdiplus_rules::pixel::gdi::HANDLE_FLAGS;
use sake_gdiplus_rules::pixel::palette::Palette;
use sake_gdiplus_rules::pixel::plane::Plane;
use sake_gdiplus_rules::status::Status;
use sake_save::Save;
use sake_user32_core::cursors::Hcursor;
use sake_user32_core::iconinfo::Reading;
use sake_user32_core::iconshown::{Shown, shown};
use sake_winapi::alloc::Allocate;
use sake_winapi::args::Hicon;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::HandleOut;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use crate::cases::GdiplusCase;
use crate::image::calls::State;
use crate::image::create::{owned_size, with_block};
use crate::image::leave::lost;
use crate::objects::{Shelf, answer, give, give_nothing, refused};

/// ERROR_INVALID_FUNCTION。絵を作れた後の最後のエラー (guest/gdiphic.golden)。
const INVALID_FUNCTION: u32 = 1;
/// ERROR_INVALID_CURSOR_HANDLE。無いハンドルの後の最後のエラー。
const INVALID_CURSOR_HANDLE: u32 = 1402;

/// `GdipCreateBitmapFromHICON` の借りる状態。
pub struct FromIcon<'a> {
    /// 絵と画素とゲストのメモリ。
    pub image: State<'a>,
    /// user32 のアイコンを読む状態。
    pub icons: Reading<'a>,
}

/// 画素のメモリを確保した後の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Copying {
    /// 作る絵の画素の並び (`scan0` はまだ 0)。
    plane: Plane,
    /// 画素を写すアイコン。
    icon: u32,
    /// 出力先の番地。
    out: u32,
}

/// `icon` の指すもの。
fn look(icons: &Reading<'_>, icon: u32) -> Result<Shown, Halt> {
    shown(icons, Hcursor(icon)).map_err(|case| Halt::Refused(Case::from(case)))
}

/// `GdipCreateBitmapFromHICON(アイコン, 出力先)`。
///
/// # 契約
/// - 拒む: 画素を読めないアイコン ([`shown`])、番号が尽きれば `ObjectsRunOut`、書けなければ access violation
/// - 後: 起きていなければ GdiplusNotInitialized、出力先が NULL なら InvalidParameter で出力先に触れない。カーソルと白黒のアイコンは NULL を書いて InvalidParameter、無いハンドルはさらに最後のエラーを ERROR_INVALID_CURSOR_HANDLE にする。色の面を持つアイコンは 32 ビットの ARGB の絵のポインタを書いて Ok (最後のエラーは ERROR_INVALID_FUNCTION) で、画素の確保に失敗すれば NULL を書いて最後のエラーは ERROR_NOT_ENOUGH_MEMORY の InvalidParameter @test(sake::guests gdiphic::the_default_host_matches_windows)
pub struct CreateFromIcon;

impl Operation for CreateFromIcon {
    type Args = (Hicon, Va);
    type State<'a> = FromIcon<'a>;
    type Ask = Allocate;
    type Next = Copying;

    fn start(state: FromIcon<'_>, (icon, out): Self::Args) -> Result<Step<Allocate, Copying>, Halt> {
        let FromIcon { image: mut state, icons } = state;
        if let Some(status) = refused(state.running, &[out]) {
            return Ok(Step::Done(answer(status)));
        }
        let size = match look(&icons, icon.0)? {
            Shown::Colored { size, .. } => size,
            Shown::Plain => return Ok(Step::Done(give_nothing(&mut state.guest, Status::InvalidParameter, out)?)),
            Shown::Nothing => {
                give_nothing(&mut state.guest, Status::InvalidParameter, out)?;
                return Ok(Step::Done(Answer::fail(WinError::code::<INVALID_CURSOR_HANDLE>(), Status::InvalidParameter.code())));
            }
        };
        let Some((stride, bytes)) = owned_size(PixelFormat::Argb32, size) else { return Err(Halt::Refused(GdiplusCase::HugeImage.into())) };
        let plane = Plane { format: PixelFormat::Argb32, width: size.width, height: size.height, stride, scan0: 0 };
        Ok(Step::Ask(Allocate(vec![bytes]), Copying { plane, icon: icon.0, out: out.get() }))
    }

    fn resume(state: FromIcon<'_>, next: Copying, reply: Option<Vec<u32>>) -> Result<Step<Allocate, Copying>, Halt> {
        let FromIcon { image, icons } = state;
        let out = Va::new(next.out);
        with_block(image, (reply, HandleOut::narrow(out)), |mut state, block| {
            let Shown::Colored { argb, .. } = look(&icons, next.icon)? else { return Err(Halt::Broken(lost())) };
            let bytes: Vec<u8> = argb.iter().flat_map(|color| color.to_le_bytes()).collect();
            state.guest.write(Va::new(block), &bytes)?;
            let State { made, images, sheets, mut guest, .. } = state;
            let Some(sheet) = sheets.add(Plane { scan0: block, ..next.plane }, Palette::of(next.plane.format), true) else { return Err(Halt::Refused(GdiplusCase::ObjectsRunOut.into())) };
            if let Some(held) = sheets.held.get_mut(&sheet) {
                held.flags = HANDLE_FLAGS;
            }
            give(Shelf { made, table: images }, &mut guest, Image::of(sheet), out)?;
            Ok(Step::Done(Answer::fail(WinError::code::<INVALID_FUNCTION>(), Status::Ok.code())))
        })
    }
}
