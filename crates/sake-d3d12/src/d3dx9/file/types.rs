//! 呼び出し元の頼みと、作ったテクスチャ。

use super::*;

/// 画像の出所。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Source {
    /// ゲストのメモリ。
    #[save(1)]
    Memory,
    /// ANSI の名前のファイル。
    #[save(2)]
    Ansi(#[save(1)] Va),
    /// UTF-16 の名前のファイル。
    #[save(3)]
    Wide(#[save(1)] Va),
    /// モジュールの資源 (ANSI の名前)。
    #[save(4)]
    ResourceAnsi(#[save(1)] ResourceName),
    /// モジュールの資源 (UTF-16 の名前)。
    #[save(5)]
    ResourceWide(#[save(1)] ResourceName),
}

/// モジュールと資源の名前の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct ResourceName {
    /// モジュール (NULL は実行ファイル)。
    #[save(1)]
    pub module: u32,
    /// 名前の番地 (番号ならその番号)。
    #[save(2)]
    pub name: Va,
}

/// 読んでいるファイルと、読み終えた中身。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Reading {
    /// 呼び出し元の頼み。
    #[save(1)]
    pub(super) ask: Ask,
    /// 読み終えた中身。
    #[save(2)]
    pub(super) bytes: Vec<u8>,
}

/// 呼び出し元の頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Ask {
    /// 装置。
    #[save(1)]
    pub(super) device: u32,
    /// ファイルの中身の番地 (ファイルの版は読み終えるまで 0)。
    #[save(2)]
    pub(super) data: Va,
    /// ファイルのバイト数。
    #[save(3)]
    pub(super) size: u32,
    /// 幅。
    #[save(4)]
    pub(super) width: u32,
    /// 高さ。
    #[save(5)]
    pub(super) height: u32,
    /// 段。
    #[save(6)]
    pub(super) mips: u32,
    /// 使い方。
    #[save(7)]
    pub(super) usage: u32,
    /// 形式。
    #[save(8)]
    pub(super) format: u32,
    /// 置き場。
    #[save(9)]
    pub(super) pool: u32,
    /// フィルタ。
    #[save(10)]
    pub(super) filter: u32,
    /// 下の段のフィルタ。
    #[save(11)]
    pub(super) mip_filter: u32,
    /// 色抜きの色。
    #[save(12)]
    pub(super) key: u32,
    /// D3DXIMAGE_INFO の出力先 (NULL なら書かない)。
    #[save(13)]
    pub(super) info: Va,
    /// テクスチャのポインタの出力先。
    #[save(14)]
    pub(super) out: Va,
    /// 画像の出所。
    #[save(15, absent = Source::Memory)]
    pub(super) source: Source,
    /// パレットの出力先 (NULL なら書かない)。
    #[save(16, absent = Va::new(0))]
    pub(super) palette: Va,
    /// 立体の奥行き。
    #[save(17, absent = 1)]
    pub(super) depth: u32,
    /// 作るテクスチャの形。
    #[save(18, absent = Shape::Flat)]
    pub(super) shape: Shape,
}

/// 作ったテクスチャ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Made {
    /// 呼び出し元へ渡すテクスチャ。
    #[save(1)]
    pub target: u32,
    /// DEFAULT の置き場に書くための SYSTEMMEM の写し (0 は無い)。
    #[save(2)]
    pub staging: u32,
    /// 幅。
    #[save(3)]
    pub width: u32,
    /// 高さ。
    #[save(4)]
    pub height: u32,
    /// 頼んだ段の数。
    #[save(5)]
    pub mips: u32,
    /// 形式。
    #[save(6)]
    pub format: u32,
    /// 奥行き。
    #[save(7, absent = 1)]
    pub depth: u32,
}

impl Job {
    /// ファイルを読んで置いたブロック。
    pub(in crate::d3dx9) const fn held(&self) -> Option<Va> {
        self.ask.held()
    }
}

impl Made {
    /// 画素を書くテクスチャ。
    pub(super) const fn written(self) -> u32 {
        if self.staging == 0 { self.target } else { self.staging }
    }
}

/// 面の一つと、GetDesc とロックで分かったこと。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Surface {
    /// 面。
    #[save(1)]
    pub(super) object: u32,
    /// 形式。
    #[save(2)]
    pub(super) format: u32,
    /// 幅。
    #[save(3)]
    pub(super) width: u32,
    /// 高さ。
    #[save(4)]
    pub(super) height: u32,
    /// ロックした行の間のバイト数。
    #[save(5)]
    pub(super) pitch: u32,
    /// ロックした番地。
    #[save(6)]
    pub(super) bits: u32,
    /// 奥行き。
    #[save(7, absent = 1)]
    pub(super) depth: u32,
    /// ロックした面の間のバイト数。
    #[save(8, absent = 0)]
    pub(super) slice: u32,
}
