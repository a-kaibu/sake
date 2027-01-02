//! 論理的な色空間 (gdi32 の `CreateColorSpaceA`・`CreateColorSpaceW`・`GetColorSpace`・`SetColorSpace`・
//! `GetLogColorSpaceA`・`GetLogColorSpaceW`・`DeleteColorSpace`)。
//!
//! 全て Windows 実機 (guest/colorsp.golden と guest/colorspw.golden) で測った。
//! - LOGCOLORSPACE は署名・版・大きさ (A は 0x148、W は 0x24C ちょうど)・種類 (0・sRGB・Windows)・意図 (1・2・4・8) が
//!   合わなければ ERROR_INVALID_COLORSPACE。色度とガンマは確かめない。
//! - sRGB と Windows の種類は、渡した名前によらず sRGB のプロファイルの名前を答える。種類 0 は名前が空でなければならない。
//! - プロセスで初めて sRGB の名前を求めたとき (作るときか、標準の色空間を読むとき) だけ、最後のエラーが 2 になる。

use sake_winapi::encoding::Encoding;
use sake_num::Clamped as _;
use sake_save::Save;
use sake_winapi::error::WinError;

pub mod calls;
pub mod profile;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// LCS_SIGNATURE ("PSOC") と版。
const SIGNATURE: u32 = 0x5053_4F43;
const VERSION: u32 = 0x400;
/// LCS_CALIBRATED_RGB・LCS_sRGB・LCS_WINDOWS_COLOR_SPACE。
const CALIBRATED: u32 = 0;
const SRGB: u32 = 0x7352_4742;
const WINDOWS: u32 = 0x5769_6E20;
/// LOGCOLORSPACEA と LOGCOLORSPACEW の長さ。
pub const LENGTH_A: u32 = 0x148;
/// LOGCOLORSPACEW の長さ。
pub const LENGTH_W: u32 = 0x24C;
/// ERROR_PROFILE_NOT_FOUND。
const PROFILE_NOT_FOUND: WinError = WinError::code::<2016>();
/// ERROR_INVALID_COLORSPACE。
const INVALID_COLORSPACE: WinError = WinError::code::<2017>();
/// ERROR_ICM_NOT_ENABLED。
const ICM_NOT_ENABLED: WinError = WinError::code::<2012>();
/// 色のプロファイルのディレクトリと、sRGB と Windows の種類の色空間の名前。
const PROFILES: &str = "C:\\Windows\\system32\\spool\\drivers\\color\\";
const SRGB_PROFILE: &str = "sRGB Color Space Profile.icm";

/// 色空間: 種類と意図と、色度とガンマの 12 語。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct ColorSpace {
    /// 種類 (0・sRGB・Windows)。
    kind: u32,
    /// 意図 (1・2・4・8)。
    intent: u32,
    /// lcsEndpoints の 9 語と、赤・緑・青のガンマ。確かめずにそのまま持つ。
    shape: [u32; 12],
}

/// SetICMMode が初めて ON にするときの、色空間の変換の作り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transform {
    /// 標準のオブジェクト: 作れて、最後のエラーは 0。
    Ready,
    /// 名前のある色空間: 作れて、最後のエラーは名前を初めて求めたときだけ変わる。
    Named,
    /// 種類 0 の色空間: 作れて、最後のエラーは ERROR_ACCESS_DENIED。
    Denied,
    /// 端点とガンマの無い種類 0 の色空間: 作れず ERROR_INVALID_PARAMETER。
    Invalid,
    /// 端点とガンマの一部だけが 0 の種類 0 の色空間 (Windows で測っていない)。
    Unmeasured,
}

impl ColorSpace {
    /// 標準の色空間 (GetStockObject の 20)。
    pub const STANDARD: ColorSpace = ColorSpace {
        kind: SRGB,
        intent: 4,
        shape: [0x6B91, 0x3DB8, 0x70E, 0x5793, 0xA9BA, 0x1BF4, 0x38AA, 0x188E, 0x12888, 0x23333, 0x23333, 0x23333],
    };

    /// 色の管理を初めて ON にするときの、この色空間の変換の作り方。
    ///
    /// # 契約
    /// - 後: 標準のオブジェクト (`stock`) は `Ready`、名前のあるものは `Named`、種類 0 は、端点とガンマの 12 語が全て 0 なら `Invalid`、どれも 0 でなければ `Denied`、他は `Unmeasured` @kani(gdi_color_transform) @test(sake::guests colorspw::the_default_host_matches_windows)
    #[must_use]
    pub fn transform(&self, stock: bool) -> Transform {
        if stock {
            Transform::Ready
        } else if self.profiled() {
            Transform::Named
        } else if self.shape.iter().all(|word| *word == 0) {
            Transform::Invalid
        } else if self.shape.iter().all(|word| *word != 0) {
            Transform::Denied
        } else {
            Transform::Unmeasured
        }
    }

    /// 種類が sRGB のプロファイルの名前を持つか。
    ///
    /// # 契約
    /// - 後: 種類が 0 でなければ真 @kani(gdi_color_space_head)
    #[must_use]
    pub const fn profiled(&self) -> bool {
        self.kind != CALIBRATED
    }
}

/// LOGCOLORSPACE の見出しの 17 語 `head` を確かめて色空間にする。`length` は A か W の長さ。
///
/// # 契約
/// - 拒む: 署名・版・大きさ・種類・意図のどれかが合わなければ `None` @kani(gdi_color_space_head)
/// - 後: 種類・意図・残りの 12 語をそのまま持つ色空間 @kani(gdi_color_space_head) @test(sake::guests colorsp::the_default_host_matches_windows)
fn checked(head: [u32; 17], length: u32) -> Option<ColorSpace> {
    let [signature, version, size, kind, intent, _, _, _, _, _, _, _, _, _, _, _, _] = head;
    let mut shape = [0; 12];
    for (slot, word) in shape.iter_mut().zip(head.iter().skip(5)) {
        *slot = *word;
    }
    let known = signature == SIGNATURE && version == VERSION && size == length && matches!(kind, CALIBRATED | SRGB | WINDOWS) && matches!(intent, 1 | 2 | 4 | 8);
    known.then_some(ColorSpace { kind, intent, shape })
}

/// 種類 0 の色空間に付けた名前が、色のプロファイルのディレクトリに無いと分かるか。
///
/// # 契約
/// - 後: 道筋の区切り (`\`・`/`・`:`) を含まず、sRGB のプロファイルの名前とも違えば真 @test(only_plain_unknown_names_are_missing)
fn missing_profile(name: &[u16]) -> bool {
    let folded = |unit: u16| match u8::try_from(unit) {
        Ok(byte) => u16::from(byte.to_ascii_lowercase()),
        // ASCII でない単位はそのまま比べる。
        Err(std::num::TryFromIntError { .. }) => unit,
    };
    let plain = !name.iter().any(|unit| br"\/:".iter().any(|byte| *unit == u16::from(*byte)));
    plain && !name.iter().map(|unit| folded(*unit)).eq(SRGB_PROFILE.bytes().map(|byte| folded(u16::from(byte))))
}

/// 色空間 `next` を選んだときの最後のエラー。
///
/// # 契約
/// - 後: 前と同じなら `None` (変えない)。色の管理を ON にしたことのある DC か標準の色空間なら 0、他は ERROR_ICM_NOT_ENABLED @kani(gdi_color_space_selected) @test(sake::guests colorsp::the_default_host_matches_windows)
const fn selected_error(same: bool, managed: bool, standard: bool) -> Option<WinError> {
    if same {
        None
    } else if managed || standard {
        Some(WinError::SUCCESS)
    } else {
        Some(ICM_NOT_ENABLED)
    }
}

/// 色空間 `space` の LOGCOLORSPACE の見出しの 17 語 (文字種 `encoding`)。
///
/// # 契約
/// - 後: [`checked`] が同じ色空間に読む 17 語 @kani(gdi_color_space_told)
const fn told_words(space: &ColorSpace, encoding: Encoding) -> [u32; 17] {
    let [a, b, c, d, e, f, g, h, i, j, k, l] = space.shape;
    [SIGNATURE, VERSION, encoding.pick(LENGTH_A, LENGTH_W), space.kind, space.intent, a, b, c, d, e, f, g, h, i, j, k, l]
}

/// 色空間 `space` の LOGCOLORSPACE のバイト (文字種 `encoding`)。
///
/// # 契約
/// - 後: 17 語の見出しと名前。A は名前の NUL まで (残りの入れ物には触らない)、W は 0 で埋めた 0x24C バイト @test(sake::guests colorsp::the_default_host_matches_windows)
#[must_use]
pub fn log_bytes(space: &ColorSpace, encoding: Encoding) -> Vec<u8> {
    let mut bytes = Vec::new();
    for word in told_words(space, encoding) {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    let parts = if space.profiled() { [PROFILES, SRGB_PROFILE] } else { ["", ""] };
    for byte in parts.iter().flat_map(|part| part.bytes()) {
        bytes.push(byte);
        if encoding == Encoding::Wide {
            bytes.push(0);
        }
    }
    if encoding == Encoding::Wide {
        bytes.resize(usize::clamped(LENGTH_W), 0);
    } else {
        bytes.push(0);
    }
    bytes
}
