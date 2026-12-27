//! 画素の並びと面。

use super::*;

/// 画素の置き場所。
#[derive(Debug, Save)]
pub(in crate::d3d9) enum Pixels {
    /// CPU が Lock できる: ゲストのメモリの先頭の番地。
    #[save(1)]
    Guest(#[save(1)] Va),
    /// CPU が Lock できない色の面。描く命令は、画素を読むまで溜める。
    #[save(2)]
    Host(#[save(1)] Drawing),
    /// 深度の面 (値を読む方法は無い) の標本の数と質。
    #[save(3)]
    Depth(#[save(1)] [u32; 2]),
}

impl Pixels {
    /// ホストに置いた色の面。
    ///
    /// # 契約
    /// - 拒む: ホストに置いた色の面でなければ `None`
    /// - 後: 面の画素と溜めた命令 @test(sake::guests d3d9init::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self) -> Option<&mut Drawing>)]
    pub(in crate::d3d9) const fn host_mut(&mut self) -> Option<&mut Drawing> {
        match self {
            Pixels::Host(drawing) => Some(drawing),
            Pixels::Guest(_) | Pixels::Depth(_) => None,
        }
    }
}

/// 面の画素の並びの、ゲストのメモリでの大きさと 32 ビットの色への直し。
pub(in crate::d3d9) trait Extent: Sized {
    /// 幅 `width` 画素の一行の塊のバイト数 (詰め物の無い長さ)。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `End`
    /// - 後: 塊の数と塊のバイト数の積 @test(sake::guests d3d9format::the_default_host_matches_windows)
    fn line(self, width: u32) -> Result<u32, End>;

    /// 画素の行の幅 (バイト)。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `End`
    /// - 後: [`Self::line`] を 4 の倍数に切り上げた値 @test(sake::guests d3d9format::the_default_host_matches_windows)
    fn pitch(self) -> Result<u32, End>;

    /// 画素の全てのバイト数。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `End`
    /// - 後: 行の幅と塊の行の数の積 @test(sake::guests d3d9format::the_default_host_matches_windows)
    fn bytes(self) -> Result<u32, End>;

    /// [`Shape::converted`] の形式の画素 `raw` の矩形 `part` を、幅が面と同じ 32 ビットの画素 `into` の同じ所に書く。
    ///
    /// # 契約
    /// - 拒む: 行の幅が収まらなければ `End`
    /// - 後: [`Shape::unpack_part`] の画素 @test(sake::guests d3d9format::the_default_host_matches_windows)
    fn unpack(self, format: Format, raw: &[u8], part: Rect<u32>, into: &mut [u8]) -> Result<(), End>;

    /// 画素 `raw` の全てを 32 ビットの色にしたもの。32 ビットの色の形式はそのまま。
    ///
    /// # 契約
    /// - 拒む: 大きさが収まらなければ `End`
    /// - 後: [`Shape::expanded`] の画素 @test(sake::guests d3d9format::the_default_host_matches_windows)
    fn unpacked(self, raw: Rc<Vec<u8>>) -> Result<Rc<Vec<u8>>, End>;
}

impl Extent for Shape {
    fn line(self, width: u32) -> Result<u32, End> {
        self.line_bytes(width).ok_or(state("面の行の幅"))
    }

    fn pitch(self) -> Result<u32, End> {
        self.row_bytes().ok_or(state("面の行の幅"))
    }

    fn bytes(self) -> Result<u32, End> {
        self.total_bytes().ok_or(state("面のバイト数"))
    }

    fn unpack(self, format: Format, raw: &[u8], part: Rect<u32>, into: &mut [u8]) -> Result<(), End> {
        self.unpack_part(format, raw, part, into).ok_or(state("面の行の幅"))
    }

    fn unpacked(self, raw: Rc<Vec<u8>>) -> Result<Rc<Vec<u8>>, End> {
        self.expanded(raw).ok_or(state("面のバイト数"))
    }
}

/// 面かテクスチャの一つの段。
#[derive(Debug, Save)]
pub(in crate::d3d9) struct Image {
    /// 形。
    #[save(1)]
    pub(in crate::d3d9) shape: Shape,
    /// 画素。
    #[save(2)]
    pub(in crate::d3d9) pixels: Pixels,
    /// Lock か GetDC で貸しているか。
    #[save(3)]
    pub(super) hold: Hold,
    /// 描く命令に最後に渡した、ゲストのメモリの画素の写し。
    #[save(4)]
    pub(in crate::d3d9) sent: Option<Rc<Vec<u8>>>,
    /// CPU が Lock できる描く先の面として作ったか (CreateRenderTarget の引数)。
    #[save(5)]
    pub(in crate::d3d9) lockable: bool,
}

/// 面の画素を CPU に貸している形。一度に一つだけ。
#[derive(Debug, Default, Save)]
pub(super) enum Hold {
    /// 貸していない。
    #[default]
    #[save(1)]
    Free,
    /// Lock している。
    #[save(2)]
    Locked,
    /// GetDC で DC を貸している。
    #[save(3)]
    Dc(#[save(1)] Lent),
}

impl Image {
    /// 画素 `pixels` を持つ、貸していない面。
    pub(in crate::d3d9) const fn new(shape: Shape, pixels: Pixels) -> Self {
        Image { shape, pixels, hold: Hold::Free, sent: None, lockable: false }
    }

    /// D3DSURFACE_DESC の八語。
    ///
    /// # 契約
    /// - 後: 深度の面なら作ったときの標本の数と質、他は 0 の [`Shape::desc`] @test(sake::guests d3d9chain::the_default_host_matches_windows)
    pub(in crate::d3d9) const fn desc(&self) -> [u32; 8] {
        self.shape.desc(self.samples())
    }

    /// 標本の数と質。
    ///
    /// # 契約
    /// - 後: 深度の面なら作ったときの組、他は 0 @test(sake::guests d3d9chain::the_default_host_matches_windows)
    pub(super) const fn samples(&self) -> [u32; 2] {
        match self.pixels {
            Pixels::Depth(samples) => samples,
            Pixels::Guest(_) | Pixels::Host(_) => [0, 0],
        }
    }

    /// 深度の面が、大きさ `target` の標本を重ねない描く先を覆うか。
    ///
    /// # 契約
    /// - 後: 標本を重ねず、幅も高さも `target` 以上なら真 @test(sake::guests d3d9chain::the_default_host_matches_windows)
    pub(in crate::d3d9) const fn covers(&self, target: Shape) -> bool {
        let [count, _] = self.samples();
        count == 0 && self.shape.width >= target.width && self.shape.height >= target.height
    }

    /// CPU が Lock できない色の面 (画素は 0)。
    pub(in crate::d3d9) fn hosted(shape: Shape) -> Result<Self, End> {
        let (Ok(width), Ok(height)) = (u16::try_from(shape.width), u16::try_from(shape.height)) else {
            return Err(state("CPU が Lock できない面の大きさ"));
        };
        let mut drawing = Drawing::new(Size { width, height }, shape.has_alpha());
        if let Some(format) = shape.converted() {
            // 0 の画素の塊も、色にすると 0 とは限らない (アルファの無い形式と DXT1 は不透明の黒)。
            let zeros = vec![0; host_len(shape.bytes()?)];
            drawing.write(|pixels| shape.unpack(format, &zeros, shape.bounds(), pixels))?;
        }
        Ok(Image::new(shape, Pixels::Host(drawing)))
    }

    /// 単独の面が持つゲストのメモリの領域の先頭。
    pub(in crate::d3d9) const fn memory(&self) -> Option<Va> {
        match self.pixels {
            Pixels::Guest(base) => Some(base),
            Pixels::Host(_) | Pixels::Depth(_) => None,
        }
    }

    /// GetDC で DC を貸しているか。
    ///
    /// # 契約
    /// - 後: DC を貸していれば真 @test(sake::guests d3d9tex::the_default_host_matches_windows)
    pub(in crate::d3d9) const fn drawn_on(&self) -> bool {
        matches!(self.hold, Hold::Dc(_))
    }

    /// 立体の段に Lock の印を付ける。
    ///
    /// # 契約
    /// - 前: 貸していない @caller
    /// - 後: Lock している @test(sake::guests d3d9volume::the_default_host_matches_windows)
    pub(in crate::d3d9) const fn hold_locked(&mut self) {
        self.hold = Hold::Locked;
    }

    /// Lock を解く。
    ///
    /// # 契約
    /// - 後: Lock していれば解いて真、他は何も変えず偽 @test(sake::guests d3d9volume::the_default_host_matches_windows)
    pub(in crate::d3d9) const fn release_lock(&mut self) -> bool {
        let locked = matches!(self.hold, Hold::Locked);
        if locked {
            self.hold = Hold::Free;
        }
        locked
    }

    /// Lock も GetDC もしていないか。
    ///
    /// # 契約
    /// - 後: 画素を貸していなければ真 @test(sake::guests d3d9tex::the_default_host_matches_windows)
    pub(in crate::d3d9) const fn idle(&self) -> bool {
        matches!(self.hold, Hold::Free)
    }
}
