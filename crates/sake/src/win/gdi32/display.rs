//! 表示の装置の DC (gdi32 の `CreateDCA`・`CreateICA` の "DISPLAY")。
//!
//! 全て Windows 実機 (guest/createdc.golden) で測った。
//! - CreateDCA("DISPLAY" か "display", NULL, NULL, NULL): 画面と同じ能力の、GetDC(NULL) と別の DC を作る。最後の
//!   エラーは変えない。GetObjectType は OBJ_DC (3)。知らない装置の名前 ("SAKEDRV") は NULL で、最後のエラーは変えない。
//! - ReleaseDC(NULL, その DC): TRUE を返すが DC は残る (GetObjectType は 3 のまま)。その後の DeleteDC は何度でも
//!   FALSE で、最後のエラーは変えない。
//! - DeleteDC(その DC) (ReleaseDC の前): TRUE で、最後のエラーは変えない。消した後も GetObjectType は 3 を返し、
//!   ReleaseDC(NULL, その DC) は 0 と ERROR_DC_NOT_FOUND (1425)。
//! - CreateICA("DISPLAY") (guest/createic.golden): 能力と GetObjectType は CreateDCA の DC と同じ。ReleaseDC(NULL, その DC) は消す前から
//!   0 と ERROR_DC_NOT_FOUND で、その後の DeleteDC は TRUE。
//! - 消した後の DeleteDC は FALSE で、最後のエラーは変えない (guest/createdc.golden の lower・createic.golden の display)。

#[cfg(kani)]
mod proofs;

use crate::win::cases::Gdi32Case;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::error::WinError;
use crate::win::Reply;
use crate::win::ctx::Ctx;
use crate::win::gdi32::{Gdi, Hgdi};
use crate::end::End;
use crate::guest::Va;
use kome::Resource;

/// 表示の装置の DC の関数。
pub static APIS: [Api; 2] = [
    api!(Gdi32, "CreateDCA", create_dc_a),
    api!(Gdi32, "CreateICA", create_ic_a),
];

/// 装置の名前の長さの上限 (読む名前は "DISPLAY" と比べるだけなので、それより長ければ別の名前)。
const DRIVER_LIMIT: usize = 260;

/// CreateDCA・CreateICA で作った表示の装置の DC の段階。ハンドルは使い回さないので、消した後も段階を覚えておく。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Display {
    /// CreateDCA で作ったまま。
    Live,
    /// CreateICA で作ったまま (ReleaseDC で返せない)。
    Information,
    /// ReleaseDC(NULL, ..) が TRUE を返した後 (DC は残る)。
    Released,
    /// DeleteDC で消した後 (DC として使えないが GetObjectType は OBJ_DC)。
    Deleted,
}

/// 表示の装置の DC への ReleaseDC(NULL, ..) の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Release {
    /// TRUE を返し、DC を残して段階を `Released` にする。
    Keep,
    /// 0 と最後のエラー。
    Fail(WinError),
    /// Windows で測っていない段階。
    Unmeasured,
}

/// 表示の装置の DC への DeleteDC の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delete {
    /// DC を消して TRUE。最後のエラーは変えない。
    Remove,
    /// FALSE。DC は残り、最後のエラーは変えない。
    Refuse,
}

/// 段階 `display` の DC への ReleaseDC(NULL, ..) の答え。
///
/// # 契約
/// - 後: CreateDCA で作ったままなら `Keep`、CreateICA の DC か消した後なら ERROR_DC_NOT_FOUND の `Fail`、ReleaseDC の後 (測っていない) は `Unmeasured` @test(sake::guests createdc::the_default_host_matches_windows) @test(sake::guests createic::the_default_host_matches_windows) @kani(gdi_display_transitions)
/// - 変える: なし
///
/// 篩型で絞らない: 列挙はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(Display) -> Release)]
#[must_use]
pub const fn release_answer(display: Display) -> Release {
    match display {
        Display::Live => Release::Keep,
        Display::Information | Display::Deleted => Release::Fail(WinError::DC_NOT_FOUND),
        Display::Released => Release::Unmeasured,
    }
}

/// 段階 `display` の DC への DeleteDC の答え。
///
/// # 契約
/// - 後: 作ったままなら `Remove`、ReleaseDC の後か消した後なら `Refuse` @test(sake::guests createdc::the_default_host_matches_windows) @test(sake::guests createic::the_default_host_matches_windows) @kani(gdi_display_transitions)
/// - 変える: なし
///
/// 篩型で絞らない: 列挙はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(Display) -> Delete)]
#[must_use]
pub const fn delete_answer(display: Display) -> Delete {
    match display {
        Display::Live | Display::Information => Delete::Remove,
        Display::Released | Display::Deleted => Delete::Refuse,
    }
}

/// 装置の名前 `driver` が表示の装置 ("DISPLAY"、ASCII の大文字と小文字を区別しない) か。
///
/// # 契約
/// - 後: ASCII の大文字と小文字を除いて "DISPLAY" と等しければ真 @test(sake::guests createdc::the_default_host_matches_windows) @kani(gdi_display_driver_name)
/// - 変える: なし
///
/// 篩型で絞らない: 切れ端はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(&[u8]) -> bool)]
#[must_use]
pub const fn is_display_driver(driver: &[u8]) -> bool {
    driver.eq_ignore_ascii_case(b"DISPLAY")
}

impl Gdi {
    /// 表示の装置の DC を、作ったままの段階 `display` で作る。
    ///
    /// # 契約
    /// - 拒む: オブジェクトが尽きれば `None`
    /// - 後: 画面へ描く新しい DC を作り、段階 `display` で覚えてハンドルを返す @test(sake::guests createdc::the_default_host_matches_windows)
    /// - 変える: self.objects, self.next, self.displays
    /// - 失敗: 何も変えない @test(sake::guests createdc::the_default_host_matches_windows)
    pub fn create_display_dc(&mut self, display: Display) -> Option<Hgdi> {
        let handle = self.screen_dc()?;
        self.displays.insert(handle, display);
        Some(handle)
    }

    /// CreateDCA で作った表示の装置の DC の段階。
    ///
    /// # 契約
    /// - 拒む: CreateDCA で作った DC でなければ `None`
    /// - 後: その DC の今の段階 @test(sake::guests createdc::the_default_host_matches_windows)
    /// - 変える: なし
    #[must_use]
    pub fn display(&self, handle: Hgdi) -> Option<Display> {
        self.displays.get(&handle).copied()
    }

    /// 表示の装置の DC を ReleaseDC の後の段階にする (DC は残す)。
    ///
    /// # 契約
    /// - 後: CreateDCA で作った DC なら段階が `Released` @test(sake::guests createdc::the_default_host_matches_windows)
    /// - 変える: self.displays
    pub fn release_display(&mut self, handle: Hgdi) {
        if let Some(display) = self.displays.get_mut(&handle) {
            *display = Display::Released;
        }
    }

    /// 表示の装置の DC を消す。ハンドルと段階 `Deleted` は覚えておく。
    ///
    /// # 契約
    /// - 後: DC が無く、CreateDCA で作った DC なら段階が `Deleted` @test(sake::guests createdc::the_default_host_matches_windows)
    /// - 変える: self.objects, self.displays
    pub fn delete_display(&mut self, handle: Hgdi) {
        self.objects.remove(&handle);
        if let Some(display) = self.displays.get_mut(&handle) {
            *display = Display::Deleted;
        }
    }
}

/// 装置の名前から DC を作る (CreateDCA と CreateICA)。
///
/// # 契約
/// - 拒む: NULL の装置の名前、装置・ポート・DEVMODE の指定、読めない名前 (Windows で測っていない) なら `End`。オブジェクトが尽きれば `Limit`
/// - 後: "DISPLAY" (大文字と小文字を区別しない) なら画面へ描く新しい DC を段階 `made` で作ってハンドルを返す。他の名前は NULL。最後のエラーは変えない @test(sake::guests createdc::the_default_host_matches_windows) @test(sake::guests createic::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むために借りる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, Display, [u32; 4]) -> Result<Reply, End>)]
fn create_named(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, made: Display, [driver, device, port, devmode]: [u32; 4]) -> Result<Reply, End> {
    if driver == 0 {
        return Err(unsupported(api, Gdi32Case::NullDriverName));
    }
    if device != 0 || port != 0 || devmode != 0 {
        return Err(unsupported(api, Gdi32Case::DeviceOrPortOrDevmode));
    }
    let name = abi::read_c_string(ctx.core().process, ctx.env(), Va::new(driver), DRIVER_LIMIT).or_fault()?;
    let Ok(name) = name else {
        return Err(unsupported(api, Gdi32Case::UnreadableDriverName));
    };
    let Some(name) = name else {
        return Ok(Reply::Return(0));
    };
    if !is_display_driver(&name) {
        return Ok(Reply::Return(0));
    }
    let handle = ctx.dll_mut().create_display_dc(made).ok_or(End::Limit(Resource::Objects))?;
    Ok(Reply::Return(handle.0))
}

/// # 契約
/// - 拒む: [`create_named`] の拒むもの
/// - 後: [`create_named`] の DC @test(sake::guests createdc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`create_named`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn create_dc_a(ctx: &mut Ctx<'_, '_, Gdi>, (driver, device, port, devmode): (u32, u32, u32, u32)) -> Result<Reply, End> {
    create_named(ctx, "CreateDCA", Display::Live, [driver, device, port, devmode])
}

/// # 契約
/// - 拒む: [`create_named`] の拒むもの
/// - 後: [`create_named`] の DC (段階は `Information`) @test(sake::guests createic::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`create_named`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn create_ic_a(ctx: &mut Ctx<'_, '_, Gdi>, (driver, device, port, devmode): (u32, u32, u32, u32)) -> Result<Reply, End> {
    create_named(ctx, "CreateICA", Display::Information, [driver, device, port, devmode])
}
