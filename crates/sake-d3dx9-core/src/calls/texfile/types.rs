//! 呼び出し元の頼みと、作ったテクスチャと、呼び出しの続き。

use sake_save::Save;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::Step as Stepped;

use super::{DEFAULT, POOL_MANAGED, Texturing};
use crate::calls::outside::Text;
use crate::calls::texture::Shape;
use crate::calls::Need;

/// 画像の出所。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Data {
    /// ゲストのメモリ。
    Guest {
        /// 番地。
        at: Va,
        /// バイト数。
        size: u32,
    },
    /// この名前のファイル。
    Named(Text),
    /// モジュールの資源。
    Resource {
        /// モジュール (NULL は実行ファイル)。
        module: u32,
        /// 名前。
        name: Text,
    },
    /// 読み終えたファイルの中身。
    File(Vec<u8>),
}

/// 呼び出し元の頼み。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Ask {
    /// 装置。
    pub(super) device: u32,
    /// 画像の出所。
    pub(super) data: Data,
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

impl Made {
    /// 最後のエラーに ERROR_MOD_NOT_FOUND を置く頼み。
    pub(in crate::calls) const fn noting(next: Texturing) -> Stepped<Need, Texturing> {
        Stepped::Ask(Need::Note(WinError::MOD_NOT_FOUND), next)
    }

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
/// 呼んで戻りを待っている方法。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Step {
    /// Ex の装置かを聞く QueryInterface。
    Pool,
    /// 見つかった IDirect3DDevice9Ex の Release。
    PoolReleased,
    /// 写しの CreateTexture。
    Staged,
    /// 画像から書く段の GetSurfaceLevel。
    Surface,
    /// その GetDesc。
    Described,
    /// その LockRect。
    Locked,
    /// その AddRef。
    Held,
    /// その UnlockRect。
    Unlocked,
    /// その AddRef を返す Release。
    Released,
    /// GetSurfaceLevel を返す Release。
    Dropped,
    /// GetType。
    Kind,
    /// GetLevelCount。
    Count,
    /// 上の段を作る元の GetSurfaceLevel(0)。
    Base,
    /// 下の段の GetSurfaceLevel。
    Lower,
    /// 下の段の GetDesc。
    LowerDescribed,
    /// 上の段の一度目の GetDesc。
    UpperDescribed,
    /// 上の段の二度目の GetDesc。
    UpperAgain,
    /// 上の段の LockRect。
    UpperLocked,
    /// 上の段の AddRef。
    UpperHeld,
    /// 下の段の二度目の GetDesc。
    LowerAgain,
    /// 下の段の LockRect。
    LowerLocked,
    /// 下の段の AddRef。
    LowerHeld,
    /// 下の段の UnlockRect。
    LowerUnlocked,
    /// 下の段の AddRef を返す Release。
    LowerReleased,
    /// 上の段の UnlockRect。
    UpperUnlocked,
    /// 上の段の AddRef を返す Release。
    UpperReleased,
    /// 上の段の GetSurfaceLevel を返す Release。
    UpperDropped,
    /// 最後の段の Release。
    LastDropped,
    /// UpdateTexture。
    Updated,
    /// 写しの Release。
    StagingReleased,
    /// 失敗したときの、テクスチャの Release。
    Abandoned,
}

/// 方法を呼んで待つ間の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Job {
    /// 呼び出し元の頼み。
    pub(super) ask: Ask,
    /// 作ったテクスチャ。
    pub(super) made: Made,
    /// 書いている段の面。
    pub(super) surface: Surface,
    /// 一つ上の段の面。
    pub(super) upper: Surface,
    /// 書いている段。
    pub(super) level: u32,
    /// 段の数。
    pub(super) levels: u32,
    /// 頼みの答え。
    pub(super) answer: u32,
    /// 待っている方法。
    pub(super) step: Step,
    /// 書いている立方体の面。
    pub(super) face: u32,
    /// ファイルから書いた最後の段。
    pub(super) loaded: u32,
}

impl Ask {
    /// Ex でない版の頼み。
    pub(super) const fn plain(device: u32, data: Data, out: Va) -> Ask {
        Ask { device, data, width: DEFAULT, height: DEFAULT, mips: DEFAULT, usage: 0, format: 0, pool: POOL_MANAGED, filter: DEFAULT, mip_filter: DEFAULT, key: 0, info: Va::new(0), out, palette: Va::new(0), depth: DEFAULT, shape: Shape::Flat }
    }

    /// 装置。
    pub(in crate::calls) const fn device(&self) -> u32 {
        self.device
    }

    /// 使い方。
    pub(in crate::calls) const fn usage(&self) -> u32 {
        self.usage
    }

    /// 置き場。
    pub(in crate::calls) const fn pool(&self) -> u32 {
        self.pool
    }

    /// 作るテクスチャの形。
    pub(in crate::calls) const fn shape(&self) -> Shape {
        self.shape
    }
}
