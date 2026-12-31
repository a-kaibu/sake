//! ゲストの作った源の色からパレットを選ぶ (IWICPalette::InitializeFromBitmap と、パレットを選ぶ形式の変換器の初期化)。
//! ゲストの方法の呼び出し、ブロックの確保、物を作ることは殻で、[`Wanted`] で頼む。
//!
//! 全て Windows 実機 (guest/wicguestpal.golden・guest/wicguestcut.golden) で測った。F は GetPixelFormat、T は
//! QueryInterface(IWICBitmapSourceTransform)、U は QueryInterface({7543696A-BC8D-46B0-5F81-8D95728972BE})、S は GetSize、
//! R は GetResolution、P は CopyPalette。一度目の F が道を決める。
//! - 24bppBGR: F U F [P] S S F R [P] の後、一度目の S の大きさの全体を一回の CopyPixels で写す (形式は三度目の F)。
//! - 他: F T F S を聞き、二度目の F が
//!   - 24bppBGR なら F [P] F R [P] の後、全体を一回で写す (そのまま通る変換器)。
//!   - CMYK なら F S T R の後、一行ずつ写す (三度目の F は CMYK か 32bppBGRA)。
//!   - 他なら U F S [P] R の後、一行ずつ写す (三度目の F は CMYK でない)。
//! - 一行ずつの写しの行の幅は、二度目の S の幅で数える。
//! - F・S・R・P・CopyPixels の失敗はそのまま返す。成功の答え (S_FALSE) は成功と扱う。QueryInterface の失敗は無視する。

use sake_core::end::Broken;
use sake_image::{Format, Size};
use sake_num::guid;
use sake_winapi::step::{Answer, Halt, Step};

use crate::answering::{Stop, settled};
use crate::guestly::ask_format;
pub use crate::object::calls::State;
use crate::refusal::{Refusal, code};

mod asking;
mod reading;
#[cfg(test)]
mod tests;
mod types;

pub use types::{Asking, Colored, Next, Path, Reading, Start, Supplied, Wanted};

/// IUnknown の QueryInterface。
const QUERY_INTERFACE: u32 = 0;
/// GetResolution。
const GET_RESOLUTION: u32 = 5;
/// CopyPalette。
const COPY_PALETTE: u32 = 6;
/// CopyPixels。
const COPY_PIXELS: u32 = 7;
/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;

/// IWICBitmapSourceTransform。
const IID_TRANSFORM: [u8; 16] = guid(0x3B16_811B_6A43_4EC9_B713_3D5A_0C13_B940);
/// 形式の変換器が、変換を決めた後で源に尋ねるインターフェイス (CI の windows-2025 で IID を測った)。
const IID_CONVERTING: [u8; 16] = guid(0x7543_696A_BC8D_46B0_5F81_8D95_7289_72BE);

/// 進む先。
type Stepped = Result<Step<Wanted, Next>, Stop>;

/// 源に聞き始める。
///
/// # 契約
/// - 前: 引数とパレットは確かめた後 @caller
/// - 拒む: 源の表を読めなければ access violation
/// - 後: GetPixelFormat の呼び出し @test(sake_windowscodecs_core::sampling::tests::a_source_is_asked_and_copied)
pub fn start(mut state: State<'_>, start: Start) -> Result<Step<Wanted, Next>, Halt> {
    finished(ask_format(&mut state.guest, (start.source, state.word), Next::First(start)), 0)
}

/// 大きさ `size` の CMYK の源を、形式・大きさ・インターフェイスを聞き終えた所から読む。
///
/// # 契約
/// - 拒む: 源の表を読めなければ access violation
/// - 後: GetResolution の呼び出し @test(sake_windowscodecs_core::sampling::tests::an_inked_source_starts_with_the_resolution)
pub fn inked(mut state: State<'_>, start: Start, size: Size) -> Result<Step<Wanted, Next>, Halt> {
    let asking = Asking { start, path: Path::Inked, size, wide: size.width, high: size.height, format: Format::Cmyk32, palette: 0, indexed: false };
    finished(asking::resolved(&mut state, asking), 0)
}

/// 頼みが済んだ後。
///
/// # 契約
/// - 拒む: 源の答えの失敗はそのまま返す。源がほかのインターフェイスに答えれば `ForeignInterface`、知らない形式なら `UnmeasuredFormat` で止まる
/// - 後: 次の頼みか、読みの答え @test(sake_windowscodecs_core::sampling::tests::a_source_is_asked_and_copied) @test(sake::guests wicguestpal::the_default_host_matches_windows) @test(sake::guests wicguestcut::the_default_host_matches_windows)
pub fn resume(mut state: State<'_>, next: Next, supplied: Supplied) -> Result<Step<Wanted, Next>, Halt> {
    let held = next.palette();
    let step = match supplied {
        Supplied::Returned(returned) => asking::returned(&mut state, next, &returned),
        Supplied::Made(made) => asking::made(&mut state, next, made),
        Supplied::Block(block) => reading::allocated(&mut state, next, block),
        Supplied::Done => match next {
            Next::Done(value) => Ok(done(value)),
            Next::First(_) | Next::Asked(..) | Next::Second(..) | Next::Made(..) | Next::Early(_) | Next::Size(_) | Next::Converting(_) | Next::Resized(_) | Next::Third(_) | Next::Palette(_) | Next::Passed(_) | Next::Fourth(_) | Next::Again(_) | Next::Resolution(_) | Next::Whole(_) | Next::Rows(..) | Next::Copied(_) => Err(misplaced()),
        },
    };
    finished(step, held)
}

/// 止まらない断りは、持っているパレット `held` を離してから答える。
fn finished(step: Stepped, held: u32) -> Result<Step<Wanted, Next>, Halt> {
    match step {
        Ok(step) => Ok(step),
        Err(Stop::Refused(refusal)) => Ok(release(held, code(refusal))),
        Err(Stop::Halted(halt)) => settled(Err(Stop::Halted(halt))).map(Step::Done),
    }
}

/// パレット `palette` を離してから `value` で終える。持っていなければすぐ終える。
const fn release(palette: u32, value: u32) -> Step<Wanted, Next> {
    if palette == 0 {
        return done(value);
    }
    Step::Ask(Wanted::Finish { palette, block: 0, inked: false, loaded: false }, Next::Done(value))
}

/// 答え `value` で終える。
const fn done(value: u32) -> Step<Wanted, Next> {
    Step::Done(Answer::new(value))
}

/// 頼みと違う答え。
fn misplaced() -> Stop {
    Halt::Broken(Broken::State("色を採る頼みと違う答えが届いた")).into()
}

/// 大きすぎる大きさの断り。
fn overflow() -> Stop {
    Refusal::ValueOverflow.into()
}
