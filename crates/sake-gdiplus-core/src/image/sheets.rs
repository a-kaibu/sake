//! 絵の画素の持ち方。画素はゲストのメモリにあり、写し (GdipCloneImage) は同じ画素を分け合う (guest/gdipshare.golden)。

use sake_gdiplus_rules::pixel::palette::Palette;
use sake_gdiplus_rules::pixel::plane::Plane;
use sake_gdiplus_rules::status::Status;
use sake_kernel32_core::handles::keys::FileKey;
use sake_ordered::BTreeMap;
use sake_save::Save;

/// 貸し出している長方形の左上と高さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Loan {
    /// 左端。
    pub x: u32,
    /// 上端。
    pub y: u32,
    /// 高さ。
    pub height: u32,
}

/// ファイルか流れから読んだ絵の、画素の他の値。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Source {
    /// `GdipGetImageFlags` の答え。
    pub flags: u32,
    /// 絵が参照を持つ流れ。
    pub stream: u32,
    /// 持っている参照の数。
    pub holds: u32,
    /// ファイルから読んだ絵が開いたまま持つファイル。
    pub file: Option<FileKey>,
}

/// 絵が分け合う画素とパレット。
#[derive(Debug, Save)]
pub struct Sheet {
    /// 画素。
    pub plane: Plane,
    /// パレット。
    pub palette: Palette,
    /// 貸し出している長方形。
    pub loan: Option<Loan>,
    /// 貸し出している間の答え。貸し出していない画素を一度でも返されると、WrongState から Win32Error に変わったままになる。
    pub busy: Status,
    /// 分け合う絵の数。
    pub users: u32,
    /// GDI+ が確保した画素か。
    pub owned: bool,
    /// ファイルか流れから読んだ絵の値。
    pub source: Option<Source>,
    /// 大きさを指定せずに描くと、画素の数と違う大きさになる解像度か。
    pub resized: bool,
}

/// 番号ごとの [`Sheet`]。
#[derive(Debug, Default, Save)]
pub struct Sheets {
    /// 番号と中身。
    pub held: BTreeMap<u32, Sheet>,
    /// これまでに作った数。次の番号になる。
    pub made: u32,
}

impl Sheets {
    /// 全て捨てる (GDI+ が終わるとき)。
    pub fn clear(&mut self) {
        self.held.clear();
    }
}
