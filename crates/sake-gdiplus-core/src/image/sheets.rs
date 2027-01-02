//! 絵の画素の持ち方。画素はゲストのメモリにあり、写し (GdipCloneImage) は同じ画素を分け合う (guest/gdipshare.golden)。

use sake_gdiplus_rules::frames::Animation;
use sake_gdiplus_rules::loaded::{RawFormat, Resolution};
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
    /// 絵が参照を持つ流れ。
    pub stream: u32,
    /// 持っている参照の数。
    pub holds: u32,
    /// ファイルから読んだ絵が開いたまま持つファイル。
    pub file: Option<FileKey>,
}

/// 絵を回したとき、画素の解像度がどうなるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum OnTurn {
    /// 持ち続ける。
    Keeps,
    /// 画面の解像度になる。形式を直して写した画素の解像度はこちら (guest/gdipimx.golden)。
    Forgets,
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
    /// GDI+ が確保した画素のブロック。下から上へ並ぶ画素では `scan0` と違う番地。呼び元の画素なら `None`。
    pub block: Option<u32>,
    /// `GdipGetImageFlags` の答え。
    pub flags: u32,
    /// ファイルか流れから読んだ絵の値。
    pub source: Option<Source>,
    /// 大きさを指定せずに描くと、画素の数と違う大きさになる解像度か。
    pub resolution: Resolution,
    /// 回した後の [`Sheet::resolution`]。
    pub on_turn: OnTurn,
    /// `GdipGetImageRawFormat` の答え。
    pub raw: RawFormat,
    /// 画素かパレットを書いたか。読んだ絵の写しの印が変わる。
    pub written: bool,
    /// GIF のコマとプロパティ。
    pub animation: Option<Animation>,
    /// GIF のプロパティを読み終えているか。初めて読む呼び出しは最後のエラーを 0 にする。
    pub cached: bool,
    /// GIF のコマを選ぶ呼び出しをしたか。
    pub selected: bool,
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
    /// 一つの絵が使う、貸し出していない画素 `plane` を加え、番号を返す。
    ///
    /// # 契約
    /// - 後: 番号が尽きれば `None` で、何も加えない @test(sake_gdiplus_core::image::calls::tests::an_image_is_made_shared_and_left)
    #[must_use]
    pub fn add(&mut self, plane: Plane, palette: Palette, owned: bool) -> Option<u32> {
        let key = self.made;
        self.made = key.checked_add(1)?;
        self.held.insert(key, Sheet { plane, palette, loan: None, busy: Status::WrongState, users: 1, block: owned.then_some(plane.scan0), flags: plane.format.image_flags(), source: None, resolution: Resolution::SCREEN, on_turn: OnTurn::Keeps, raw: RawFormat::Memory, written: false, animation: None, cached: false, selected: false });
        Some(key)
    }

    /// 全て捨てる (GDI+ が終わるとき)。
    pub fn clear(&mut self) {
        self.held.clear();
    }
}
