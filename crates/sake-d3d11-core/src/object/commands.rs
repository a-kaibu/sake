//! 文脈に積む命令と、遅延文脈。

use sake_mem::guest::Va;
use sake_save::Save;

use crate::clear::Sheet;
use crate::copy::Region;
use crate::lives::Id;
use crate::pipeline::Pipeline;
use crate::recording::Mapped;
use crate::vertices::Instances;

/// 資源の中の範囲 (記録に持つ形。組の欄を持つ型の derive(Clone) は Flux が落ちる)。
#[derive(Clone, Copy, Debug, Save)]
pub struct Area {
    /// 角。
    pub corner: [u32; 3],
    /// 寸法。
    pub size: [u32; 3],
}

impl From<Region> for Area {
    fn from((corner, size): Region) -> Self {
        Self { corner, size }
    }
}

impl From<Area> for Region {
    fn from(Area { corner, size }: Area) -> Self {
        (corner, size)
    }
}

/// 中身を変えるか、順番に意味のある命令。引数は確かめ終えた値で、ゲストのメモリから読む物は写してある。
#[derive(Clone, Debug, Save)]
pub enum Command {
    /// 面を一つの画素で塗る。
    Fill {
        /// 対象の資源。
        resource: Id,
        /// 塗る面の並び。
        sheets: Vec<Sheet>,
        /// 面が重ならないか。
        apart: bool,
        /// 塗る画素のバイト。
        pixel: Vec<u8>,
        /// 覆うビット。
        mask: Vec<u8>,
    },
    /// 詰めた行の並びを、資源の番の範囲へ書く。
    Write {
        /// 書き先の資源。
        to: Id,
        /// 番の番号。
        sub: u32,
        /// 写す範囲。
        region: Area,
        /// 詰めた行の並び。
        bytes: Vec<u8>,
    },
    /// 資源の範囲を、実行する時の中身で別の資源へ写す。
    Copy {
        /// 書き先の資源。
        to: Id,
        /// 書き先の番。
        to_sub: u32,
        /// 書き先の位置と大きさ。
        place: Area,
        /// 写し元の資源。
        from: Id,
        /// 写し元の番。
        from_sub: u32,
        /// 写す範囲。
        region: Area,
    },
    /// 標本の多い面をまとめる。
    Resolve {
        /// 書き先の資源。
        to: Id,
        /// 書き先の番。
        to_sub: u32,
        /// 写し元の資源。
        from: Id,
        /// 写し元の番。
        from_sub: u32,
        /// DXGI の形式。
        format: u32,
    },
    /// 縮小した段を順に作る。
    Mips {
        /// 対象の資源。
        resource: Id,
        /// DXGI の形式。
        format: u32,
        /// 体積の資源か。
        volume: bool,
        /// 作る段の番号の並び。
        steps: Vec<u32>,
    },
    /// 三角形を、記録した時の文脈の状態で描く。
    Draw {
        /// 記録した時の文脈の状態。
        pipeline: Box<Pipeline<Id>>,
        /// 描く頂点の数。
        count: u32,
        /// 頂点の順番。
        order: Order,
        /// 実体の繰り返し。
        instances: Instances,
    },
    /// 引数のバッファを実行する時に読んで描く。
    Indirect {
        /// 記録した時の文脈の状態。
        pipeline: Box<Pipeline<Id>>,
        /// 引数のバッファ。
        arguments: Id,
        /// 引数を読み始めるバイト位置。
        offset: u32,
        /// 番号の描画か。
        listed: bool,
    },
    /// 計算の段を、記録した時の文脈の状態で、組の数だけ動かす。
    Dispatch {
        /// 記録した時の文脈の状態。
        pipeline: Box<Pipeline<Id>>,
        /// x・y・z の組の数。
        groups: [u32; 3],
    },
    /// 計算の段を、実行する時の引数のバッファの組の数だけ動かす。
    DispatchIndirect {
        /// 記録した時の文脈の状態。
        pipeline: Box<Pipeline<Id>>,
        /// 引数のバッファ。
        arguments: Id,
        /// 引数を読み始めるバイト位置。
        offset: u32,
    },
    /// 順番の無い見え方の隠れた数えを置き換える。
    Count {
        /// 順番の無い見え方。
        view: Id,
        /// 置き換える数え。
        value: u32,
    },
    /// 順番の無い見え方の隠れた数えをバッファに写す。
    CopyCount {
        /// 数えを写すバッファ。
        into: Id,
        /// 引数を読み始めるバイト位置。
        offset: u32,
        /// 順番の無い見え方。
        view: Id,
    },
    /// 問い合わせを始める。
    Begin(Id),
    /// 問い合わせを終える。
    End(Id),
}

impl Command {
    /// 命令が指す物。記録している間は内の参照を一つずつ持つ。
    ///
    /// # 契約
    /// - 後: 指す物の並び @test(sake::guests d3d11deferred::the_default_host_matches_windows)
    #[must_use]
    pub fn objects(&self) -> Vec<Id> {
        match self {
            Command::Fill { resource, .. } | Command::Mips { resource, .. } => vec![*resource],
            Command::Write { to, .. } => vec![*to],
            Command::Copy { to, from, .. } | Command::Resolve { to, from, .. } => vec![*to, *from],
            Command::Draw { pipeline, .. } | Command::Dispatch { pipeline, .. } => pipeline.all(),
            Command::Indirect { pipeline, arguments, .. } | Command::DispatchIndirect { pipeline, arguments, .. } => pipeline.all().into_iter().chain([*arguments]).collect(),
            Command::Begin(query) | Command::End(query) => vec![*query],
            Command::Count { view, .. } => vec![*view],
            Command::CopyCount { into, view, .. } => vec![*into, *view],
        }
    }
}

/// 遅延コンテキスト。
#[derive(Debug, Default, Save)]
pub struct Deferred {
    /// 文脈の状態。
    pub pipeline: Pipeline<Id>,
    /// 記録した命令。
    pub commands: Vec<Command>,
    /// この列で捨てて写した領域 (新しい順に後ろ)。
    pub maps: Vec<Mapped<Va>>,
}

impl Deferred {
    /// 内の参照を持つ物。
    ///
    /// # 契約
    /// - 後: 結び付けた物と、記録した命令の指す物 @test(sake::guests d3d11deferred::the_default_host_matches_windows)
    #[must_use]
    pub fn holding(&self) -> Vec<Id> {
        self.pipeline.all().into_iter().chain(self.commands.iter().flat_map(Command::objects)).collect()
    }
}

/// 描く頂点の選び方。
#[derive(Clone, Copy, Debug, Save)]
pub enum Order {
    /// 並んだ頂点の最初。
    Run(u32),
    /// 番号のバッファの中の最初と、番号に足す値。
    Listed(u32, u32),
}

impl Order {
    /// 頂点の列の初めの番号のうち、SV_VertexID に数えない分 (初めの頂点か、番号に足す値)。
    #[must_use]
    pub const fn uncounted(self) -> u32 {
        match self {
            Self::Run(first) => first,
            Self::Listed(_, more) => more,
        }
    }
}
