//! D3DXFONT_DESC。

use sake_kernel32_core::codepage::{self, CodePage};
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

/// 名前の欄の単位の数。
pub const FACE_UNITS: usize = 32;
/// D3DXFONT_DESCW の大きさ。
pub const WIDE_BYTES: usize = 88;
/// D3DXFONT_DESCA の大きさ。
pub const ANSI_BYTES: usize = 56;
/// LOGFONTW の大きさ。
pub const LOGFONT_BYTES: usize = 92;
/// DEFAULT_QUALITY。
const DEFAULT_QUALITY: u8 = 0;
/// CLEARTYPE_NATURAL_QUALITY ではなく、d3dx が DEFAULT_QUALITY の代わりに覚える ANTIALIASED_QUALITY。
const ANTIALIASED_QUALITY: u8 = 4;

/// 一つの記述。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Desc {
    /// Height (符号付きの値の語)。
    #[save(1)]
    pub height: u32,
    /// Width。
    #[save(2)]
    pub width: u32,
    /// Weight。
    #[save(3)]
    pub weight: u32,
    /// MipLevels。
    #[save(4)]
    pub mips: u32,
    /// Italic (BOOL)。
    #[save(5)]
    pub italic: u32,
    /// CharSet、OutputPrecision、Quality、PitchAndFamily。
    #[save(6)]
    pub kinds: [u8; 4],
    /// FaceName。名前の後ろは 0。
    #[save(7)]
    pub face: [u16; FACE_UNITS],
}

/// 名前の欄にする。最初の 0 の前の多くても 31 単位。
#[must_use]
pub fn face_of(units: &[u16]) -> [u16; FACE_UNITS] {
    let mut face = [0; FACE_UNITS];
    for (to, &unit) in face.iter_mut().zip(units.iter().take_while(|&&unit| unit != 0).take(FACE_UNITS - 1)) {
        *to = unit;
    }
    face
}

/// バイト列の名前を欄にする。コードページで読めなければ `None`。
#[must_use]
pub fn face_of_ansi(bytes: &[u8], page: CodePage) -> Option<[u16; FACE_UNITS]> {
    let end = bytes.iter().position(|&byte| byte == 0).absent(Absent::NotFound, bytes.len());
    Some(face_of(&codepage::wide(bytes.get(..end)?, page)?))
}

/// `bytes` の `at` 語目。
fn word(bytes: &[u8], at: usize) -> Option<u32> {
    bytes.as_chunks::<4>().0.get(at).map(|chunk| u32::from_le_bytes(*chunk))
}

/// D3DXFONT_DESC の頭の 24 バイト。
fn head(bytes: &[u8]) -> Option<Desc> {
    let kinds = *bytes.get(20..)?.first_chunk::<4>()?;
    Some(Desc { height: word(bytes, 0)?, width: word(bytes, 1)?, weight: word(bytes, 2)?, mips: word(bytes, 3)?, italic: word(bytes, 4)?, kinds, face: [0; FACE_UNITS] })
}

impl Desc {
    /// D3DXFONT_DESCW を読む。
    #[must_use]
    pub fn from_wide(bytes: &[u8; WIDE_BYTES]) -> Option<Desc> {
        let units: Vec<u16> = bytes.get(24..)?.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes(*pair)).collect();
        Some(Desc { face: face_of(&units), ..head(bytes)? })
    }

    /// D3DXFONT_DESCA を読む。
    #[must_use]
    pub fn from_ansi(bytes: &[u8; ANSI_BYTES], page: CodePage) -> Option<Desc> {
        Some(Desc { face: face_of_ansi(bytes.get(24..)?, page)?, ..head(bytes)? })
    }

    /// d3dx が覚える形。DEFAULT_QUALITY は ANTIALIASED_QUALITY にする。
    #[must_use]
    pub fn kept(mut self) -> Desc {
        let [_, _, quality, _] = &mut self.kinds;
        if *quality == DEFAULT_QUALITY {
            *quality = ANTIALIASED_QUALITY;
        }
        self
    }

    fn head_bytes(&self) -> impl Iterator<Item = u8> {
        [self.height, self.width, self.weight, self.mips, self.italic].into_iter().flat_map(u32::to_le_bytes).chain(self.kinds)
    }

    /// D3DXFONT_DESCW のバイト。
    #[must_use]
    pub fn wide_bytes(&self) -> Vec<u8> {
        self.head_bytes().chain(self.face.iter().flat_map(|unit| unit.to_le_bytes())).collect()
    }

    /// D3DXFONT_DESCA のバイト。コードページに無い文字なら `None`。
    #[must_use]
    pub fn ansi_bytes(&self, page: CodePage) -> Option<Vec<u8>> {
        let end = self.face.iter().position(|&unit| unit == 0).absent(Absent::NotFound, FACE_UNITS);
        let mut face = codepage::ansi(self.face.get(..end)?, page)?;
        face.truncate(FACE_UNITS - 1);
        face.resize(FACE_UNITS, 0);
        Some(self.head_bytes().chain(face).collect())
    }

    /// GDI に作らせる LOGFONTW。
    #[must_use]
    pub fn logfont(&self) -> [u8; LOGFONT_BYTES] {
        let [charset, precision, quality, pitch] = self.kinds;
        let [italic, ..] = self.italic.to_le_bytes();
        let mut bytes = [0; LOGFONT_BYTES];
        let fields = [self.height, self.width, 0, 0, self.weight].into_iter().flat_map(u32::to_le_bytes);
        let marks = [italic, 0, 0, charset, precision, 0, quality, pitch];
        let face = self.face.iter().flat_map(|unit| unit.to_le_bytes());
        for (to, from) in bytes.iter_mut().zip(fields.chain(marks).chain(face)) {
            *to = from;
        }
        bytes
    }
}
