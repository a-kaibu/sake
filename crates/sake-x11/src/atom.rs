//! 名前と番号の表。1 から 68 は、サーバーを始める前から決まっている (X11 の Predefined Atoms)。

/// 決まっている名前。番号は並びの順で、1 から。
const PREDEFINED: [&str; 68] = [
    "PRIMARY", "SECONDARY", "ARC", "ATOM", "BITMAP", "CARDINAL", "COLORMAP", "CURSOR", "CUT_BUFFER0", "CUT_BUFFER1",
    "CUT_BUFFER2", "CUT_BUFFER3", "CUT_BUFFER4", "CUT_BUFFER5", "CUT_BUFFER6", "CUT_BUFFER7", "DRAWABLE", "FONT", "INTEGER",
    "PIXMAP", "POINT", "RECTANGLE", "RESOURCE_MANAGER", "RGB_COLOR_MAP", "RGB_BEST_MAP", "RGB_BLUE_MAP", "RGB_DEFAULT_MAP",
    "RGB_GRAY_MAP", "RGB_GREEN_MAP", "RGB_RED_MAP", "STRING", "VISUALID", "WINDOW", "WM_COMMAND", "WM_HINTS",
    "WM_CLIENT_MACHINE", "WM_ICON_NAME", "WM_ICON_SIZE", "WM_NAME", "WM_NORMAL_HINTS", "WM_SIZE_HINTS", "WM_ZOOM_HINTS",
    "MIN_SPACE", "NORM_SPACE", "MAX_SPACE", "END_SPACE", "SUPERSCRIPT_X", "SUPERSCRIPT_Y", "SUBSCRIPT_X", "SUBSCRIPT_Y",
    "UNDERLINE_POSITION", "UNDERLINE_THICKNESS", "STRIKEOUT_ASCENT", "STRIKEOUT_DESCENT", "ITALIC_ANGLE", "X_HEIGHT",
    "QUAD_WIDTH", "WEIGHT", "POINT_SIZE", "RESOLUTION", "COPYRIGHT", "NOTICE", "FONT_NAME", "FAMILY_NAME", "FULL_NAME",
    "CAP_HEIGHT", "WM_CLASS", "WM_TRANSIENT_FOR",
];

/// 名前の番号。0 はどの名前でもない。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Atom(pub(crate) u32);

/// 番号 `STRING`。
pub(crate) const STRING: Atom = Atom(31);
/// 番号 `WM_NAME`。
pub(crate) const WM_NAME: Atom = Atom(39);

/// 名前の表。番号 `n` の名前は `n - 1` 番目。
#[derive(Debug)]
pub(crate) struct Atoms(Vec<Vec<u8>>);

impl Atoms {
    pub(crate) fn new() -> Atoms {
        // 次の番号は、Xvfb が始める時に作る名前 (入力の装置の軸とボタンの名前など) を、同じ順で続ける。
        Atoms(PREDEFINED.iter().copied().chain(include_str!("atom/startup.txt").lines()).map(|name| name.as_bytes().to_vec()).collect())
    }

    /// `name` の番号。無ければ `None`。
    pub(crate) fn find(&self, name: &[u8]) -> Option<Atom> {
        let at = self.0.iter().position(|known| known == name)?;
        sake_num::len32(at.checked_add(1)?).map(Atom)
    }

    /// `name` の番号。無ければ足す。番号が尽きれば `None`。
    pub(crate) fn intern(&mut self, name: &[u8]) -> Option<Atom> {
        if let Some(found) = self.find(name) {
            return Some(found);
        }
        let number = sake_num::len32(self.0.len().checked_add(1)?)?;
        self.0.push(name.to_vec());
        Some(Atom(number))
    }

    /// 番号の名前。
    pub(crate) fn name(&self, atom: Atom) -> Option<&[u8]> {
        let at = sake_num::host_len(atom.0.checked_sub(1)?);
        self.0.get(at).map(Vec::as_slice)
    }
}
