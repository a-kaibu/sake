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

use sake_winapi::encoding::Encoding;
use kome::Resource;
use sake_save::Save;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, refuse_fault};

use crate::cases::Gdi32Case;
use crate::dc::Hgdi;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 装置の名前の長さの上限 (読む名前は "DISPLAY" と比べるだけなので、それより長ければ別の名前)。
const DRIVER_LIMIT: usize = 260;

/// 表示の装置の DC を作る表。
pub trait Devices {
    /// 画面へ描く新しい DC を段階 `made` で作る。ハンドルが尽きれば `None`。
    fn create_display_dc(&mut self, made: Display) -> Option<Hgdi>;
}

/// DC を作る関数の借りる状態。
pub struct Opening<'a> {
    /// 表示の装置の DC の表。
    pub devices: &'a mut dyn Devices,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// CreateDCA・CreateICA で作った表示の装置の DC の段階。ハンドルは使い回さないので、消した後も段階を覚えておく。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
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
#[must_use]
pub const fn is_display_driver(driver: &[u8]) -> bool {
    driver.eq_ignore_ascii_case(b"DISPLAY")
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
const fn opened(driver: Named, device: Named) -> Opened {
    match (driver, device) {
        (Named::Display, Named::Null | Named::Display | Named::Other) => Opened::Display,
        (Named::Null | Named::Other, Named::Null) => Opened::Nothing,
        (Named::Null, Named::Display) => Opened::NoPrinter,
        (Named::Null, Named::Other) | (Named::Other, Named::Display | Named::Other) => Opened::Unmeasured,
    }
}

/// 装置の名前の引数 `name` を読む (`encoding` が W なら UTF-16)。
///
/// # Errors
///
/// 読めない名前 (Windows で測っていない)。
fn read_name(guest: &mut Guest<'_>, name: Va, encoding: Encoding) -> Result<Named, Halt> {
    if name.get() == 0 {
        return Ok(Named::Null);
    }
    let found = if encoding == Encoding::Wide {
        let text = refuse_fault(guest.wide_string(name, DRIVER_LIMIT), Gdi32Case::UnreadableDriverName)?;
        // ASCII でない単位は、名前に無いバイトにする。
        text.map(|units| {
            let mut bytes = Vec::new();
            for unit in units {
                let [low, high] = unit.to_le_bytes();
                bytes.push(if high == 0 { low } else { 0xFF });
            }
            bytes
        })
    } else {
        refuse_fault(guest.c_string(name, DRIVER_LIMIT), Gdi32Case::UnreadableDriverName)?
    };
    let display = found.is_some_and(|found: Vec<u8>| is_display_driver(&found));
    Ok(if display { Named::Display } else { Named::Other })
}

/// DC を作る関数の引数: ドライバー、装置、ポート、DEVMODE。
type Names = (Va, Va, Va, Va);

/// [`opened`] のとおりに、画面へ描く新しい DC を段階 `made` で作ってハンドルを返すか、NULL を返す。最後のエラーは
/// NULL のドライバーに "DISPLAY" の装置のときだけ ERROR_INVALID_PRINTER_NAME にする。
fn open_device(opening: Opening<'_>, (driver, device, port, devmode): Names, encoding: Encoding, made: Display) -> Result<Answer, Halt> {
    let Opening { devices, mut guest } = opening;
    if port.get() != 0 || devmode.get() != 0 {
        return Err(Halt::Refused(Gdi32Case::PortOrDevmode.into()));
    }
    let driver = read_name(&mut guest, driver, encoding)?;
    let device = read_name(&mut guest, device, encoding)?;
    match opened(driver, device) {
        Opened::Display => {
            let handle = devices.create_display_dc(made).ok_or(Halt::Exhausted(Resource::Objects))?;
            Ok(Answer::new(handle.0))
        }
        Opened::Nothing => Ok(Answer::new(0)),
        Opened::NoPrinter => Ok(Answer::fail(WinError::code::<1801>(), 0)),
        Opened::Unmeasured => Err(Halt::Refused(Gdi32Case::PrinterName.into())),
    }
}

/// `CreateDCA`
///
/// # Errors
///
/// ポート・DEVMODE の指定、読めない名前、測っていない名前の組、ハンドルが尽きたとき。
pub fn create_dc_a(opening: Opening<'_>, args: (Va, Va, Va, Va)) -> Result<Answer, Halt> {
    open_device(opening, args, Encoding::Ansi, Display::Live)
}

/// `CreateDCW`
///
/// # Errors
///
/// ポート・DEVMODE の指定、読めない名前、測っていない名前の組、ハンドルが尽きたとき。
pub fn create_dc_w(opening: Opening<'_>, args: (Va, Va, Va, Va)) -> Result<Answer, Halt> {
    open_device(opening, args, Encoding::Wide, Display::Live)
}

/// `CreateICA`
///
/// # Errors
///
/// ポート・DEVMODE の指定、読めない名前、測っていない名前の組、ハンドルが尽きたとき。
pub fn create_ic_a(opening: Opening<'_>, args: (Va, Va, Va, Va)) -> Result<Answer, Halt> {
    open_device(opening, args, Encoding::Ansi, Display::Information)
}

/// `CreateICW`
///
/// # Errors
///
/// ポート・DEVMODE の指定、読めない名前、測っていない名前の組、ハンドルが尽きたとき。
pub fn create_ic_w(opening: Opening<'_>, args: (Va, Va, Va, Va)) -> Result<Answer, Halt> {
    open_device(opening, args, Encoding::Wide, Display::Information)
}
