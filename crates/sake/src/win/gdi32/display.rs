//! 表示の装置の DC (gdi32 の `CreateDCA`・`CreateDCW`・`CreateICA`・`CreateICW` の "DISPLAY")。
//!
//! 全て Windows 実機 (guest/createdc.golden と guest/dcattr.golden) で測った。CreateIC の DC も CreateDC の DC と同じに答える。
//! - CreateDCA("DISPLAY" か "display", NULL, NULL, NULL): 画面と同じ能力の、GetDC(NULL) と別の DC を作る。最後の
//!   エラーは変えない。GetObjectType は OBJ_DC (3)。知らない装置の名前 ("SAKEDRV") は NULL で、最後のエラーは変えない。
//!   "DISPLAY" のときの二つ目の引数 (装置の名前) は見ない。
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
pub static APIS: [Api; 4] = [
    api!(Gdi32, "CreateDCA", create_dc_a),
    api!(Gdi32, "CreateDCW", create_dc_w),
    api!(Gdi32, "CreateICA", create_ic_a),
    api!(Gdi32, "CreateICW", create_ic_w),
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
    /// - 変える: self.objects, self.handles, self.displays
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

/// 装置の名前の引数の読んだ結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Named {
    /// NULL。
    Null,
    /// "DISPLAY" (大文字と小文字を区別しない)。
    Display,
    /// 他の名前。
    Other,
}

/// ドライバーと装置の名前で決まる、DC を作る関数の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Opened {
    /// 表示の装置の DC を作る。
    Display,
    /// NULL を返し、最後のエラーを変えない。
    Nothing,
    /// ERROR_INVALID_PRINTER_NAME で NULL を返す。
    NoPrinter,
    /// Windows で測っていない組。
    Unmeasured,
}

/// ドライバーの名前 `driver` と装置の名前 `device` の答え。
///
/// # 契約
/// - 後: ドライバーが "DISPLAY" なら装置の名前によらず `Display`。装置の名前が無ければ `Nothing`。ドライバーが NULL で装置が "DISPLAY" なら `NoPrinter`。他は `Unmeasured` @kani(gdi_display_opened) @test(sake::guests dcattr::the_default_host_matches_windows)
/// - 変える: なし
const fn opened(driver: Named, device: Named) -> Opened {
    match (driver, device) {
        (Named::Display, Named::Null | Named::Display | Named::Other) => Opened::Display,
        (Named::Null | Named::Other, Named::Null) => Opened::Nothing,
        (Named::Null, Named::Display) => Opened::NoPrinter,
        (Named::Null, Named::Other) | (Named::Other, Named::Display | Named::Other) => Opened::Unmeasured,
    }
}

/// 装置の名前の引数 `name` を読む (`wide` なら UTF-16)。
///
/// # 契約
/// - 拒む: 読めない名前 (Windows で測っていない) なら `End`
/// - 後: NULL か、"DISPLAY" か、他か @test(sake::guests dcattr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むために借りる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, bool) -> Result<Named, End>)]
fn read_name(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, name: u32, wide: bool) -> Result<Named, End> {
    if name == 0 {
        return Ok(Named::Null);
    }
    let process = ctx.core().process;
    let found = if wide {
        let text = abi::read_wide(process, ctx.env(), Va::new(name), DRIVER_LIMIT).or_unsupported(api, Gdi32Case::UnreadableDriverName)?;
        text.map(|text| {
            let mut bytes = Vec::new();
            for unit in text.units() {
                // ASCII でない単位は、名前に無いバイトにする。
                let [low, high] = unit.to_le_bytes();
                bytes.push(if high == 0 { low } else { 0xFF });
            }
            bytes
        })
    } else {
        abi::read_c_string(process, ctx.env(), Va::new(name), DRIVER_LIMIT).or_unsupported(api, Gdi32Case::UnreadableDriverName)?
    };
    let display = found.is_some_and(|found| is_display_driver(&found));
    Ok(if display { Named::Display } else { Named::Other })
}

/// CreateDCA・CreateDCW・CreateICA・CreateICW。
///
/// # 契約
/// - 拒む: ポート・DEVMODE の指定、読めない名前、`opened` の測っていない組なら `End`。オブジェクトが尽きれば `Limit`
/// - 後: [`opened`] のとおりに、画面へ描く新しい DC を段階 `made` で作ってハンドルを返すか、NULL を返す。最後のエラーは NULL のドライバーに "DISPLAY" の装置のときだけ ERROR_INVALID_PRINTER_NAME にする @test(sake::guests createdc::the_default_host_matches_windows) @test(sake::guests dcattr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むために借りる
///
/// 篩型で絞らない: 引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, (u32, u32, u32, u32), bool, Display) -> Result<Reply, End>)]
fn open_device(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, (driver, device, port, devmode): (u32, u32, u32, u32), wide: bool, made: Display) -> Result<Reply, End> {
    if port != 0 || devmode != 0 {
        return Err(unsupported(api, Gdi32Case::PortOrDevmode));
    }
    let driver = read_name(ctx, api, driver, wide)?;
    let device = read_name(ctx, api, device, wide)?;
    match opened(driver, device) {
        Opened::Display => {
            let handle = ctx.dll_mut().create_display_dc(made).ok_or(End::Limit(Resource::Objects))?;
            Ok(Reply::Return(handle.0))
        }
        Opened::Nothing => Ok(Reply::Return(0)),
        Opened::NoPrinter => ctx.fail(WinError::code::<1801>(), 0),
        Opened::Unmeasured => Err(unsupported(api, Gdi32Case::PrinterName)),
    }
}

/// # 契約
/// - 拒む: [`open_device`] の拒むもの
/// - 後: [`open_device`] の答え @test(sake::guests createdc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn create_dc_a(ctx: &mut Ctx<'_, '_, Gdi>, args: (u32, u32, u32, u32)) -> Result<Reply, End> {
    open_device(ctx, "CreateDCA", args, false, Display::Live)
}

/// # 契約
/// - 拒む: [`open_device`] の拒むもの
/// - 後: [`open_device`] の答え @test(sake::guests dcattr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn create_dc_w(ctx: &mut Ctx<'_, '_, Gdi>, args: (u32, u32, u32, u32)) -> Result<Reply, End> {
    open_device(ctx, "CreateDCW", args, true, Display::Live)
}

/// # 契約
/// - 拒む: [`open_device`] の拒むもの
/// - 後: [`open_device`] の答え @test(sake::guests dcattr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn create_ic_a(ctx: &mut Ctx<'_, '_, Gdi>, args: (u32, u32, u32, u32)) -> Result<Reply, End> {
    open_device(ctx, "CreateICA", args, false, Display::Information)
}

/// # 契約
/// - 拒む: [`open_device`] の拒むもの
/// - 後: [`open_device`] の答え @test(sake::guests dcattr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn create_ic_w(ctx: &mut Ctx<'_, '_, Gdi>, args: (u32, u32, u32, u32)) -> Result<Reply, End> {
    open_device(ctx, "CreateICW", args, true, Display::Information)
}
