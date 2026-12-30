//! テクスチャの頼みと、呼び出しの続き。

use sake_save::Save;
use sake_winapi::guest::Va;

use crate::calls::texfile::Ask;
use crate::texture::Kind;

/// 呼び出し元の頼み。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Goal {
    /// D3DXCheckTextureRequirements: 直した値を書く先 (NULL なら書かない)。
    Check {
        /// 幅。
        width: Va,
        /// 高さ。
        height: Va,
        /// 段。
        mips: Va,
        /// 形式。
        format: Va,
        /// 奥行き。
        depth: Va,
    },
    /// D3DXCreateTexture。
    Create {
        /// テクスチャのポインタの出力先。
        texture: Va,
    },
    /// ファイルからのテクスチャ。できたら画素を書く。
    File {
        /// 呼び出し元の頼み。
        ask: Ask,
    },
}

/// 頼まれた値。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Request {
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
    /// 奥行き。
    pub(super) depth: u32,
}

/// CheckDeviceFormat に渡す装置。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Unit {
    /// IDirect3D9 (0 は GetDirect3D が失敗した)。
    pub(super) direct3d: u32,
    /// D3DCAPS9 の AdapterOrdinal。
    pub(super) adapter: u32,
    /// D3DCAPS9 の DeviceType。
    pub(super) kind: u32,
    /// 表示モードの形式。
    pub(super) display: u32,
}

/// 呼んで戻りを待っている方法。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Step {
    /// 装置の QueryInterface(IDirect3DDevice9Ex)。
    Extended,
    /// 見つかった IDirect3DDevice9Ex の Release。
    ReleaseExtended,
    /// GetDirect3D。
    Direct3d,
    /// 一度目の GetDeviceCaps。
    Caps {
        /// IDirect3D9。
        direct3d: u32,
    },
    /// GetDisplayMode。
    Mode {
        /// CheckDeviceFormat に渡す装置 (表示の形式はまだ 0)。
        unit: Unit,
    },
    /// CheckDeviceFormat。
    Format {
        /// 渡した装置。
        unit: Unit,
        /// 聞いた形式の番号。
        number: u32,
        /// ここまでに使えると答えられた形式。
        supported: u64,
    },
    /// IDirect3D9 の Release。
    ReleaseDirect3d {
        /// 使えると答えられた形式。
        supported: u64,
    },
    /// 二度目の GetDeviceCaps。
    Limits {
        /// 使う形式。
        format: u32,
    },
    /// CreateTexture の前の QueryInterface(IDirect3DDevice9Ex)。
    ExtendedAgain {
        /// 幅。
        width: u32,
        /// 高さ。
        height: u32,
        /// 段。
        mips: u32,
        /// 形式。
        format: u32,
    },
    /// CreateTexture。
    Created,
    /// キューブと立体を MANAGED で作る前の QueryInterface(IDirect3DDevice9Ex)。
    ExtendedFirst,
    /// 能力から直した値を使う前に、最後のエラーを置いた。
    Noted {
        /// 直した幅。
        width: u32,
        /// 直した高さ。
        height: u32,
        /// 直した奥行き。
        depth: u32,
        /// 直した段。
        mips: u32,
        /// 使う形式。
        format: u32,
    },
    /// ファイルからのテクスチャの CreateTexture。
    CreatedForFile {
        /// 幅。
        width: u32,
        /// 高さ。
        height: u32,
        /// 段。
        mips: u32,
        /// 形式。
        format: u32,
        /// 奥行き。
        depth: u32,
    },
}

/// 作るテクスチャの形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Shape {
    /// 平面。
    Flat,
    /// キューブ。
    Cube,
    /// 立体。
    Volume,
}

impl Shape {
    /// 規則の形。
    ///
    /// # 契約
    /// - 後: 同じ形 @test(sake::guests d3dxcube::the_default_host_matches_windows)
    pub(in crate::calls) const fn kind(self) -> Kind {
        match self {
            Shape::Flat => Kind::Flat,
            Shape::Cube => Kind::Cube,
            Shape::Volume => Kind::Volume,
        }
    }
}

/// 方法を呼んで待つ間の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Job {
    /// 呼び出し元の頼み。
    pub(super) goal: Goal,
    /// 装置。
    pub(super) device: u32,
    /// 頼まれた値。
    pub(super) request: Request,
    /// 待っている方法。
    pub(super) step: Step,
    /// テクスチャの形。
    pub(super) shape: Shape,
}
