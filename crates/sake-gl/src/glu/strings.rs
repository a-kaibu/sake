//! 誤りの名前と、gluGetString の文字列。

use super::*;

/// gluErrorString の誤りの番号と文。
pub(super) const ERRORS: [(u32, &str); 55] = [
    (0, "no error"),
    (0x500, "invalid enumerant"),
    (0x501, "invalid value"),
    (0x502, "invalid operation"),
    (0x503, "stack overflow"),
    (0x504, "stack underflow"),
    (0x505, "out of memory"),
    (100_151, "missing gluTessBeginPolygon"),
    (100_152, "missing gluTessBeginContour"),
    (100_153, "missing gluTessEndPolygon"),
    (100_154, "missing gluTessEndContour"),
    (100_155, "tesselation coordinate too large"),
    (100_156, "need combine callback"),
    (100_157, ""),
    (100_158, ""),
    (100_251, "spline order un-supported"),
    (100_252, "too few knots"),
    (100_253, "valid knot range is empty"),
    (100_254, "decreasing knot sequence knot"),
    (100_255, "knot multiplicity greater than order of spline"),
    (100_256, "endcurve() must follow bgncurve()"),
    (100_257, "bgncurve() must precede endcurve()"),
    (100_258, "missing or extra geometric data"),
    (100_259, "can't draw pwlcurves"),
    (100_260, "missing or extra domain data"),
    (100_261, "missing or extra domain data"),
    (100_262, "endtrim() must precede endsurface()"),
    (100_263, "bgnsurface() must precede endsurface()"),
    (100_264, "curve of improper type passed as trim curve"),
    (100_265, "bgnsurface() must precede bgntrim()"),
    (100_266, "endtrim() must follow bgntrim()"),
    (100_267, "bgntrim() must precede endtrim()"),
    (100_268, "invalid or missing trim curve"),
    (100_269, "bgntrim() must precede pwlcurve()"),
    (100_270, "pwlcurve referenced twice"),
    (100_271, "pwlcurve and nurbscurve mixed"),
    (100_272, "improper usage of trim data type"),
    (100_273, "nurbscurve referenced twice"),
    (100_274, "nurbscurve and pwlcurve mixed"),
    (100_275, "nurbssurface referenced twice"),
    (100_276, "invalid property"),
    (100_277, "endsurface() must follow bgnsurface()"),
    (100_278, "intersecting or misoriented trim curves"),
    (100_279, "intersecting trim curves"),
    (100_280, "UNUSED"),
    (100_281, "unconnected trim curves"),
    (100_282, "unknown knot error"),
    (100_283, "negative vertex count encountered"),
    (100_284, "negative byte-stride encounteed"),
    (100_285, "unknown type descriptor"),
    (100_286, "null control point reference"),
    (100_287, "duplicate point on pwlcurve"),
    (100_900, "invalid enumerant"),
    (100_901, "invalid value"),
    (100_902, "out of memory"),
];

/// ゲストに番地で返す glu32 の文字列の名前。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum GluString {
    /// gluErrorString の文。
    #[save(1)]
    Error(#[save(1)] u32),
    /// gluErrorUnicodeStringEXT の文。
    #[save(2)]
    Wide(#[save(1)] u32),
    /// gluGetString の文。
    #[save(3)]
    Name(#[save(1)] u32),
}

/// GLU_VERSION。
pub(super) const VERSION: u32 = 100_800;
/// GLU_EXTENSIONS。
pub(super) const EXTENSIONS: u32 = 100_801;

impl GluString {
    /// 全ての文字列の名前。
    ///
    /// # 契約
    /// - 後: 答えのある名前の全て @test(every_listed_string_has_bytes)
    #[flux_rs::spec(fn() -> _)]
    pub fn all() -> impl Iterator<Item = GluString> {
        ERRORS.iter().flat_map(|(code, _)| [GluString::Error(*code), GluString::Wide(*code)]).chain([GluString::Name(VERSION), GluString::Name(EXTENSIONS)])
    }

    /// 文字列のバイト (終わりの 0 を含む)。
    ///
    /// # 契約
    /// - 拒む: 知らない番号は `None` (Windows は NULL を返す)
    /// - 後: 文のバイト。GL_TESS_ERROR7 と 8 の広い文字の答えは、Windows と同じく 1 と 2 の狭い文字の文 @test(sake::guests glumatrix::the_default_host_matches_windows)
    #[must_use]
    #[flux_rs::spec(fn(GluString) -> Option<Vec<u8>>)]
    pub fn bytes(self) -> Option<Vec<u8>> {
        let narrow = |text: &str| [text.as_bytes(), &[0]].concat();
        let message = |code: u32| ERRORS.iter().find(|(known, _)| *known == code).map(|(_, text)| *text);
        match self {
            GluString::Error(code) => message(code).map(narrow),
            GluString::Wide(code @ (100_157 | 100_158)) => message(code.checked_sub(6)?).map(|text| [text.as_bytes(), &[0, 0, 0]].concat()),
            GluString::Wide(code) => message(code).map(|text| text.bytes().chain([0]).flat_map(|byte| u16::from(byte).to_le_bytes()).collect()),
            GluString::Name(VERSION) => Some(narrow("1.2.2.0 Microsoft Corporation")),
            GluString::Name(EXTENSIONS) => Some(narrow("GL_EXT_bgra")),
            GluString::Name(_) => None,
        }
    }
}
