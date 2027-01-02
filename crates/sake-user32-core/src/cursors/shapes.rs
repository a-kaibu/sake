//! カーソルとアイコンの絵の型。

use sake_save::Save;

use super::{FOLDER_SIDE, Hcursor};

/// CreateCursor か資源のカーソル。
#[derive(Debug, PartialEq, Eq, Save)]
pub struct Cursor {
    /// ホットスポット。
    pub hot: sake_geom::Point<i32>,
    /// 幅と高さ。
    pub size: sake_geom::Size<u32>,
    /// AND の面 (行は 2 バイトの境へ揃える)。
    pub and: Vec<u8>,
    /// XOR の面。
    pub xor: Xor,
    /// XOR の面に、高さの後の一行が続くか (CreateIconIndirect の、高さが奇数の白黒の面。GetIconInfo だけが見せる)。
    pub odd: bool,
}

/// カーソルの XOR の面。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Xor {
    /// 白黒 (行は 2 バイトの境へ揃える)。
    Mono(Vec<u8>),
    /// 色 (0x00RRGGBB、上の行から)。
    Color(Vec<u32>),
    /// アルファを持つ色 (0xAARRGGBB、上の行から)。
    Solid(Vec<u32>),
}

/// 導いた `Clone` (組の欄の `clone`) は Flux が止まるので、写せる欄は写して作る。
impl Clone for Cursor {
    fn clone(&self) -> Cursor {
        Cursor { hot: self.hot, size: self.size, and: self.and.clone(), xor: self.xor.clone(), odd: self.odd }
    }
}

/// CreateIcon の白黒のアイコン。
#[derive(Debug, PartialEq, Eq, Save)]
pub struct Mono {
    /// 幅と高さ。
    pub size: sake_geom::Size<u32>,
    /// AND の面と XOR の面 (行は 2 バイトの境へ揃える)。
    pub planes: [Vec<u8>; 2],
}

/// 導いた `Clone` (組の欄の `clone`) は Flux が止まるので、写せる欄は写して作る。
impl Clone for Mono {
    fn clone(&self) -> Mono {
        Mono { size: self.size, planes: self.planes.clone() }
    }
}

/// 資源のアイコンを読むときに求めた大きさ。同じ組でも大きさが違えば別の共有のハンドル (Windows 実機 guest/bgiwin.golden)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub enum IconSize {
    /// SM_CXICON・SM_CYICON (LoadIconA・LoadIconW)。
    Default,
    /// SM_CXSMICON・SM_CYSMICON の 16x16 (LoadImageA)。
    Small,
}

/// 共有でないアイコンの絵。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Picture {
    /// CreateIcon の白黒の面。
    Mono(Mono),
    /// シェルのフォルダーの絵。
    Folder,
    /// モジュールの資源のアイコンの組 (モジュールの番地と名前)。描ける像 (32x32 の白黒) を ExtractIconA が読んでいればその面。
    Resource(u32, sake_pe::Key, Option<Mono>),
    /// ExtractIconA がファイルから取り出したアイコン。描ける像 (32x32 の白黒) ならその面。
    Extracted(Option<Mono>),
    /// CreateIconIndirect の面。
    Indirect(Cursor),
    /// 標準のアイコンの CopyIcon の写し (標準のアイコンの番号のハンドル)。絵を描くのを Windows で測っていない。
    Stock(Hcursor),
}

impl Picture {
    /// 幅と高さ。
    ///
    /// # 契約
    /// - 拒む: 面を読んでいない資源やファイルのアイコンと CreateIconIndirect のアイコン (絵を描くのを Windows で測っていない) は `None`
    /// - 後: 白黒の面はその大きさ、フォルダーは 32 と 32 @test(sake::guests seldir::the_default_host_matches_windows)
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> Option<sake_geom::Size<u32>>)]
    pub const fn size(&self) -> Option<sake_geom::Size<u32>> {
        match self {
            Picture::Mono(mono) | Picture::Resource(_, _, Some(mono)) | Picture::Extracted(Some(mono)) => Some(mono.size),
            Picture::Folder => Some(sake_geom::Size { width: FOLDER_SIDE, height: FOLDER_SIDE }),
            Picture::Resource(_, _, None) | Picture::Extracted(None) | Picture::Indirect(_) | Picture::Stock(_) => None,
        }
    }
}

