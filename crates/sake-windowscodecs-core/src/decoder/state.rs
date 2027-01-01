//! デコーダーとその絵の状態。

use std::rc::Rc;

use sake_image::{Container, File, Picture, Reading, Reads, Rect, Shrink};
use sake_num::guid;
use sake_ole32_core::flow::Spot;
use sake_ordered::BTreeMap;
use sake_save::Save;

use super::idat::Idat;
use crate::cases::WindowscodecsCase;
use crate::grid::lines;
use crate::incoming::gif::animation::Animation;
use crate::incoming::scan::Stream;
use crate::metadata::state::Asked;

/// 読み書きする流れ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Tap {
    /// IWICStream の中の流れ (番号)。
    Inner(u32),
    /// ole32 の流れ (番地)。
    Outer(u32),
    /// ゲームの流れ (番地)。デコーダーを作るときだけ呼ぶので、後の読みは扱わない。
    Guest(u32),
}

impl Tap {
    /// ゲームの流れの番地。
    ///
    /// # 契約
    /// - 後: ゲームの流れのときだけ @test(sake_windowscodecs_core::metadata::fetching::tests::only_pending_blocks_are_fetched)
    #[must_use]
    pub const fn guest(self) -> Option<u32> {
        match self {
            Self::Guest(stream) => Some(stream),
            Self::Inner(_) | Self::Outer(_) => None,
        }
    }
}

/// デコーダーとその絵。
#[derive(Debug, Save)]
pub struct Decoding {
    /// 読む流れ。参照を一つ持つ。
    pub tap: Tap,
    /// 流れの中の、ファイルの始まり。
    pub base: u64,
    /// ファイルの中身。
    pub data: Rc<[u8]>,
    /// 読んだファイル。
    pub file: Rc<File>,
    /// 読み終えた所の位置。
    pub left: Spot<u64>,
    /// 読み終えた所を表す番号。
    pub reader: u32,
    /// 絵ごとの、写し終えた行。まだ写していない絵は無い。
    pub copied: BTreeMap<u32, Progress>,
    /// PNG の画素を広げる置き場を取ったか。
    pub roomy: bool,
    /// 縮めて読んだ JPEG の絵。
    pub shrunk: Vec<(Shrink, Rc<Picture>)>,
    /// JPEG の色のプロファイルを探したか。
    pub profiled: bool,
    /// 絵の番目 (ファイルの全体は `None`) ごとの、メタデータを読んだところ。
    pub asked: BTreeMap<Option<u32>, Asked>,
    /// メタデータの塊を探したことがあるか。
    pub handled: bool,
    /// GIF の、読み進めた所。
    pub scanned: Scanned,
    /// ゲームの流れの PNG の、画素の読み具合。
    pub idat: Option<Idat>,
    /// ゲームの流れの JPEG の、画素の読み具合。
    pub scan: Option<Stream>,
    /// ゲームの流れの GIF の、最初の絵の読み具合。
    pub animation: Option<Animation>,
}

impl Decoding {
    /// `iid` に、ほかの物と違う答え方をするか。
    ///
    /// # 契約
    /// - 拒む: GIF のデコーダーの絵の IID と、BMP でない絵の塊と変換の IID は `UnmeasuredInterface`
    /// - 後: 答えないと測った IID なら真 @kani(wic_blocks_are_refused) @test(sake::guests wicdecoder::the_default_host_matches_windows)
    pub fn denies(&self, frame: bool, iid: [u8; 16]) -> Result<bool, WindowscodecsCase> {
        denied(self.file.container, frame, iid)
    }
}

/// IID_IWICBitmapFrameDecode。
pub const IID_FRAME: [u8; 16] = guid(0x3B16811B_6A43_4EC9_A813_3D930C13B940);
/// IID_IWICMetadataBlockReader。
pub const IID_BLOCKS: [u8; 16] = guid(0xFEAA2A8D_B3F3_43E4_B25C_D1DE990A1AE1);
/// IID_IWICBitmapSourceTransform。
pub const IID_TRANSFORM: [u8; 16] = guid(0x3B16811B_6A43_4EC9_B713_3D5A0C13B940);

/// 入れ物 `container` のデコーダーか絵 (`frame`) が、`iid` に答えないと測ったか。
///
/// # 契約
/// - 拒む: GIF と ICO と TIFF のデコーダーの絵・塊・変換の IID と、BMP でない絵の塊と変換の IID は `UnmeasuredInterface`
/// - 後: 塊と変換の IID で、答えないと測ったものなら真。ほかの IID は偽 @kani(wic_blocks_are_refused) @test(sake::guests wicdecoder::the_default_host_matches_windows)
pub const fn denied(container: Container, frame: bool, iid: [u8; 16]) -> Result<bool, WindowscodecsCase> {
    let other = match iid {
        IID_BLOCKS | IID_TRANSFORM => true,
        IID_FRAME => false,
        _ => return Ok(false),
    };
    let unmeasured = if frame { other && !matches!(container, Container::Bmp) } else { matches!(container, Container::Gif | Container::Ico | Container::Tiff) };
    if unmeasured { Err(WindowscodecsCase::UnmeasuredInterface) } else { Ok(other) }
}

/// GIF を読み進めた所。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Scanned {
    /// 番目 (1 から) の絵の見出しまで。
    Upto(usize),
    /// 無い絵を探して終わりまで。次に探すか数えるときは、終わりの絵の後から読み直す。
    Missed,
    /// 終わりまで。もう読まない。
    Whole,
}

/// 絵のどこまでを写したか。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Progress {
    /// 縮めて読んだ割合。
    pub shrink: Shrink,
    /// 読んでいる所。
    pub reading: Reading,
}

impl Progress {
    /// ここから、`reads` の絵の矩形 `rect` の行を上から順に写すとき、見える行と、写し終えた所。
    ///
    /// # 契約
    /// - 後: 見える行は、前の組の残る所の他は求めた行 @test(sake::guests wicskip::the_default_host_matches_windows)
    #[must_use]
    pub fn seen(self, reads: Reads, rect: Rect) -> (Vec<u32>, Progress) {
        let groups = match reads {
            Reads::Blocks { groups } => groups,
            Reads::Lines { .. } | Reads::Once | Reads::Ahead { .. } => None,
        };
        let mut reading = self.reading;
        let mut rows = Vec::new();
        for y in lines(rect) {
            let (row, next) = match groups {
                Some(groups) => groups.read(reading, y),
                None => (y, Reading::after(y)),
            };
            rows.push(row);
            reading = next;
        }
        (rows, Progress { reading, ..self })
    }
}

/// 写しの前の、読み手の居る所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    /// 初めての写し。
    First,
    /// 前の続きか、より下の行。
    On,
    /// 前に写した行へ戻るか、割合を変える。
    Back,
}

/// 前に `progress` まで写した絵の、`shrink` の割合の `first` 行目からの写し。
///
/// # 契約
/// - 後: 写し終えた行へ戻るか割合が違えば `Back`、他は `On`。初めてなら `First` @kani(wic_copies_go_on_or_back)
#[must_use]
pub fn turn_of(progress: Option<Progress>, shrink: Shrink, first: u32) -> Turn {
    let Some(progress) = progress else { return Turn::First };
    if progress.shrink != shrink || first < progress.reading.next() { Turn::Back } else { Turn::On }
}
