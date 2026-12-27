//! 呼び出し元の頼みと、作ったテクスチャ。

use super::*;

/// 画像の出所。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Source {
    /// ゲストのメモリ。
    Memory,
    /// ANSI の名前のファイル。
    Ansi(Va),
    /// UTF-16 の名前のファイル。
    Wide(Va),
    /// モジュールの資源 (ANSI の名前)。
    ResourceAnsi(ResourceName),
    /// モジュールの資源 (UTF-16 の名前)。
    ResourceWide(ResourceName),
}

/// モジュールと資源の名前の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct ResourceName {
    /// モジュール (NULL は実行ファイル)。
    pub module: u32,
    /// 名前の番地 (番号ならその番号)。
    pub name: Va,
}

/// 読んでいるファイルと、読み終えた中身。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Reading {
    /// 呼び出し元の頼み。
    pub(super) ask: Ask,
    /// 読み終えた中身。
    pub(super) bytes: Vec<u8>,
}

/// 呼び出し元の頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Ask {
    /// 装置。
    pub(super) device: u32,
    /// ファイルの中身の番地 (ファイルの版は読み終えるまで 0)。
    pub(super) data: Va,
    /// ファイルのバイト数。
    pub(super) size: u32,
    /// 幅。
    pub(super) width: u32,
    /// 高さ。
    pub(super) height: u32,
    /// 段。
    pub(super) mips: u32,
    /// 使い方。
    pub(super) usage: u32,
    /// 形式。
    pub(super) format: u32,
    /// 置き場。
    pub(super) pool: u32,
    /// フィルタ。
    pub(super) filter: u32,
    /// 下の段のフィルタ。
    pub(super) mip_filter: u32,
    /// 色抜きの色。
    pub(super) key: u32,
    /// D3DXIMAGE_INFO の出力先 (NULL なら書かない)。
    pub(super) info: Va,
    /// テクスチャのポインタの出力先。
    pub(super) out: Va,
    /// 画像の出所。
    pub(super) source: Source,
    /// パレットの出力先 (NULL なら書かない)。
    pub(super) palette: Va,
    /// 立体の奥行き。
    pub(super) depth: u32,
    /// 作るテクスチャの形。
    pub(super) shape: Shape,
}

/// 作ったテクスチャ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Made {
    /// 呼び出し元へ渡すテクスチャ。
    pub target: u32,
    /// DEFAULT の置き場に書くための SYSTEMMEM の写し (0 は無い)。
    pub staging: u32,
    /// 幅。
    pub width: u32,
    /// 高さ。
    pub height: u32,
    /// 頼んだ段の数。
    pub mips: u32,
    /// 形式。
    pub format: u32,
    /// 奥行き。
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
    pub(super) object: u32,
    /// 形式。
    pub(super) format: u32,
    /// 幅。
    pub(super) width: u32,
    /// 高さ。
    pub(super) height: u32,
    /// ロックした行の間のバイト数。
    pub(super) pitch: u32,
    /// ロックした番地。
    pub(super) bits: u32,
    /// 奥行き。
    pub(super) depth: u32,
    /// ロックした面の間のバイト数。
    pub(super) slice: u32,
}
