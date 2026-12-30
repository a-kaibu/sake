//! ゲストの作った源の上の物の状態。

use std::rc::Rc;

use sake_image::{Format, Held, Scaler, Size, Turn};
use sake_save::Save;

/// ゲストの作った源の上の向きの変換。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Turner {
    /// 源 (参照を一つ持つ)。
    pub source: u32,
    /// 向き。
    pub turn: Turn,
    /// 初期化のときに源の答えた形式。
    pub format: Format,
    /// 向きを変えた大きさ。
    pub size: Size,
}

/// ゲストの作った源の上の、初期化した大きさの変換。
#[derive(Debug, Save)]
pub struct Scaled {
    /// 源 (参照を一つ持つ)。
    pub source: u32,
    /// 計算。
    pub scaler: Rc<Scaler>,
    /// 前の CopyPixels から残る源の行。
    pub held: Held,
    /// 源が行の途中で断ったか。そのあと Windows の残す行は測れていないので、次の写しは止まる。
    pub broken: bool,
    /// 行を読む、源の写しのインターフェイス (参照を一つ持つ)。源の CopyPixels を読むなら 0。
    pub transform: u32,
}

impl Scaled {
    /// 物を消すときに参照を返すポインタを、返す順に。
    ///
    /// # 契約
    /// - 後: 源、持っていれば写しのインターフェイス @test(sake::guests wicshrunk::the_default_host_matches_windows) @test(sake::guests wicguestscale::the_default_host_matches_windows)
    #[must_use]
    pub fn held_references(&self) -> Vec<u32> {
        let transform = (self.transform != 0).then_some(self.transform);
        core::iter::once(self.source).chain(transform).collect()
    }
}

/// 写していないビットマップ。
#[derive(Clone, Copy, Debug, Save)]
pub struct Lazy {
    /// 源 (参照を一つ持つ)。
    pub source: u32,
}

/// 参照を一つずつ持つ、源と写しのインターフェイス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Links {
    /// 源。
    pub source: u32,
    /// 写しのインターフェイス。
    pub transform: u32,
}

/// ゲストの作った源の、向きを変えた写しの上の向きの変換。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Direct {
    /// 源 (参照を一つ持つ)。
    pub source: u32,
    /// 源の向きを変えた写しのインターフェイス (参照を一つ持つ)。
    pub transform: u32,
    /// 向きの指定の語 (写しのたびにそのまま渡す)。
    pub options: u32,
    /// 向き。
    pub turn: Turn,
    /// 向きを変えた大きさ。
    pub size: Size,
}

impl Direct {
    /// 大きさの変換が、頼んだ大きさ `size` を写しのインターフェイスに任せる物 (向きは変えない)。
    ///
    /// # 契約
    /// - 後: 向きの指定は 0 @test(sake::guests wicshrunk::the_default_host_matches_windows)
    #[must_use]
    pub const fn fitted(links: Links, size: Size) -> Direct {
        Direct { source: links.source, transform: links.transform, options: 0, turn: Turn::of_options(0), size }
    }

    /// 物を消すときに参照を返すポインタを、返す順に。
    ///
    /// # 契約
    /// - 後: 源、写しのインターフェイスの順 @test(sake::guests wicturned::the_default_host_matches_windows)
    #[must_use]
    pub const fn held(&self) -> [u32; 2] {
        [self.source, self.transform]
    }
}
