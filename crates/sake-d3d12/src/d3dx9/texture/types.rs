//! テクスチャの頼みと、呼び出しの続き。

use super::*;

/// 呼び出し元の頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Goal {
    /// D3DXCheckTextureRequirements: 直した値を書く先 (NULL なら書かない)。
    #[save(1)]
    Check {
        /// 幅。
        #[save(1)]
        width: Va,
        /// 高さ。
        #[save(2)]
        height: Va,
        /// 段。
        #[save(3)]
        mips: Va,
        /// 形式。
        #[save(4)]
        format: Va,
        /// 奥行き。
        #[save(5, absent = Va::new(0))]
        depth: Va,
    },
    /// D3DXCreateTexture。
    #[save(2)]
    Create {
        /// テクスチャのポインタの出力先。
        #[save(1)]
        texture: Va,
    },
    /// ファイルからのテクスチャ。できたら画素を書く。
    #[save(3)]
    File {
        /// 呼び出し元の頼み。
        #[save(1)]
        ask: file::Ask,
    },
}

/// 頼まれた値。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Request {
    /// 幅。
    #[save(1)]
    pub(super) width: u32,
    /// 高さ。
    #[save(2)]
    pub(super) height: u32,
    /// 段。
    #[save(3)]
    pub(super) mips: u32,
    /// 使い方。
    #[save(4)]
    pub(super) usage: u32,
    /// 形式。
    #[save(5)]
    pub(super) format: u32,
    /// 置き場。
    #[save(6)]
    pub(super) pool: u32,
    /// 奥行き。
    #[save(7, absent = 1)]
    pub(super) depth: u32,
}

/// CheckDeviceFormat に渡す装置。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Unit {
    /// IDirect3D9 (0 は GetDirect3D が失敗した)。
    #[save(1)]
    pub(super) direct3d: u32,
    /// D3DCAPS9 の AdapterOrdinal。
    #[save(2)]
    pub(super) adapter: u32,
    /// D3DCAPS9 の DeviceType。
    #[save(3)]
    pub(super) kind: u32,
    /// 表示モードの形式。
    #[save(4)]
    pub(super) display: u32,
}

/// 呼んで戻りを待っている方法。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Step {
    /// 装置の QueryInterface(IDirect3DDevice9Ex)。
    #[save(1)]
    Extended,
    /// 見つかった IDirect3DDevice9Ex の Release。
    #[save(2)]
    ReleaseExtended,
    /// GetDirect3D。
    #[save(3)]
    Direct3d,
    /// 一度目の GetDeviceCaps。
    #[save(4)]
    Caps {
        /// IDirect3D9。
        #[save(1)]
        direct3d: u32,
    },
    /// GetDisplayMode。
    #[save(5)]
    Mode {
        /// CheckDeviceFormat に渡す装置 (表示の形式はまだ 0)。
        #[save(1)]
        unit: Unit,
    },
    /// CheckDeviceFormat。
    #[save(6)]
    Format {
        /// 渡した装置。
        #[save(1)]
        unit: Unit,
        /// 聞いた形式の番号。
        #[save(2)]
        number: u32,
        /// ここまでに使えると答えられた形式。
        #[save(3)]
        supported: u64,
    },
    /// IDirect3D9 の Release。
    #[save(7)]
    ReleaseDirect3d {
        /// 使えると答えられた形式。
        #[save(1)]
        supported: u64,
    },
    /// 二度目の GetDeviceCaps。
    #[save(8)]
    Limits {
        /// 使う形式。
        #[save(1)]
        format: u32,
    },
    /// CreateTexture の前の QueryInterface(IDirect3DDevice9Ex)。
    #[save(9)]
    ExtendedAgain {
        /// 幅。
        #[save(1)]
        width: u32,
        /// 高さ。
        #[save(2)]
        height: u32,
        /// 段。
        #[save(3)]
        mips: u32,
        /// 形式。
        #[save(4)]
        format: u32,
    },
    /// CreateTexture。
    #[save(10)]
    Created,
    /// キューブと立体を MANAGED で作る前の QueryInterface(IDirect3DDevice9Ex)。
    #[save(11)]
    ExtendedFirst,
    /// ファイルからのテクスチャの CreateTexture。
    #[save(12)]
    CreatedForFile {
        /// 幅。
        #[save(1)]
        width: u32,
        /// 高さ。
        #[save(2)]
        height: u32,
        /// 段。
        #[save(3)]
        mips: u32,
        /// 形式。
        #[save(4)]
        format: u32,
        /// 奥行き。
        #[save(5, absent = 1)]
        depth: u32,
    },
}

/// 作るテクスチャの形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Shape {
    /// 平面。
    #[save(1)]
    Flat,
    /// キューブ。
    #[save(2)]
    Cube,
    /// 立体。
    #[save(3)]
    Volume,
}

impl Shape {
    /// 規則の形。
    ///
    /// # 契約
    /// - 後: 同じ形 @test(sake::guests d3dxcube::the_default_host_matches_windows)
    pub(super) const fn kind(self) -> Kind {
        match self {
            Shape::Flat => Kind::Flat,
            Shape::Cube => Kind::Cube,
            Shape::Volume => Kind::Volume,
        }
    }
}

/// 方法を呼んで待つ間の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Job {
    /// 呼び出し元の頼み。
    #[save(1)]
    pub(super) goal: Goal,
    /// 装置。
    #[save(2)]
    pub(super) device: u32,
    /// 頼まれた値。
    #[save(3)]
    pub(super) request: Request,
    /// 待っている方法。
    #[save(4)]
    pub(super) step: Step,
    /// テクスチャの形。
    #[save(5, absent = Shape::Flat)]
    pub(super) shape: Shape,
}
