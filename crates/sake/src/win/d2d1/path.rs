//! 道 (ID2D1PathGeometry) の開け閉めと、口 (ID2D1GeometrySink) が受けた図形の数え方。
//!
//! 口の方法は誤りを返さず、初めの誤りを覚えて Close が返す (guest/d2dfact.golden の steps の行)。

/// 口が覚える誤り。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(super) enum Fault {
    /// 順の誤り (D2DERR_WRONG_STATE)。
    State,
    /// 列挙の外の値 (E_INVALIDARG)。
    Argument,
}

/// 図形と線の数。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Counts {
    /// 図形。
    pub(super) figures: u32,
    /// 線 (閉じた図形の閉じる線を含む)。
    pub(super) segments: u32,
}

/// 口の方法の呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(super) enum Step {
    /// SetFillMode と SetSegmentFlags: 知っている値か。
    Setting(bool),
    /// BeginFigure: 知っている始め方か。
    Begin(bool),
    /// 線を足す方法: 足す線の数。
    Segments(u32),
    /// AddArc: 描ける弧か。
    Arc(bool),
    /// EndFigure: 知っている終わり方なら、閉じるか。
    End(Option<bool>),
}

/// 開いた口。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Drawing {
    /// 今までの数。
    counts: Counts,
    /// 図形の途中か。
    inside: bool,
    /// 初めの誤り。
    fault: Option<Fault>,
}

/// 道の状態。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Path {
    /// まだ開いていない。
    #[default]
    New,
    /// 口が開いている (口を閉じずに放した後も)。
    Open(Drawing),
    /// 口を閉じた: 図形があるか、誤りがあった。
    Closed(Option<Counts>),
}

impl Drawing {
    /// 誤り `fault` を、初めてなら覚える。
    ///
    /// # 契約
    /// - 後: 覚えた誤りが無ければ `fault` を覚え、あれば変えない @kani(d2d_first_fault_stays)
    /// - 変える: self
    const fn fail(&mut self, fault: Fault) {
        if self.fault.is_none() {
            self.fault = Some(fault);
        }
    }

    /// 呼び出し `step` の後の口。
    ///
    /// # 契約
    /// - 後: 誤りを覚えた口は何も変えない。図形の途中の始まり、図形の外の線と終わりは `State`、知らない値と描けない弧は `Argument` の誤り。誤りが無ければ `true` @kani(d2d_first_fault_stays) @test(sake::guests d2dfact::the_default_host_matches_windows)
    /// - 変える: self
    fn take(&mut self, step: Step) -> bool {
        if self.fault.is_some() {
            return false;
        }
        let misplaced = match step {
            Step::Setting(_) => false,
            Step::Begin(_) => self.inside,
            Step::Segments(_) | Step::Arc(_) | Step::End(_) => !self.inside,
        };
        if misplaced {
            self.fail(Fault::State);
            return false;
        }
        match step {
            Step::Setting(true) => {}
            Step::Begin(true) => {
                self.inside = true;
                self.counts.figures = self.counts.figures.saturating_add(1);
            }
            Step::Segments(count) => self.counts.segments = self.counts.segments.saturating_add(count),
            Step::Arc(true) => self.counts.segments = self.counts.segments.saturating_add(1),
            Step::End(Some(closed)) => {
                self.inside = false;
                self.counts.segments = self.counts.segments.saturating_add(u32::from(closed));
            }
            Step::Setting(false) | Step::Begin(false) | Step::Arc(false) | Step::End(None) => self.fail(Fault::Argument),
        }
        self.fault.is_none()
    }
}

#[cfg(kani)]
impl Path {
    /// 開いた口が誤りを覚えたか。
    pub(super) const fn failed(&self) -> bool {
        matches!(self, Path::Open(Drawing { fault: Some(_), .. }))
    }
}

impl Path {
    /// Open。
    ///
    /// # 契約
    /// - 拒む: 一度でも開いていれば `State`
    /// - 後: 空の口が開いている @kani(d2d_paths_open_once) @test(sake::guests d2dfact::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    pub(super) fn open(&mut self) -> Result<(), Fault> {
        match self {
            Path::New => {
                *self = Path::Open(Drawing::default());
                Ok(())
            }
            Path::Open(_) | Path::Closed(_) => Err(Fault::State),
        }
    }

    /// 口の方法の呼び出し `step`。
    ///
    /// # 契約
    /// - 後: 開いた口は [`Drawing::take`] の後の口で、受ければ `true`。閉じた後は何も変えず `false` @kani(d2d_paths_open_once) @test(sake::guests d2dfact::the_default_host_matches_windows)
    /// - 変える: self
    pub(super) fn take(&mut self, step: Step) -> bool {
        match self {
            Path::Open(drawing) => drawing.take(step),
            Path::New | Path::Closed(_) => false,
        }
    }

    /// Close。
    ///
    /// # 契約
    /// - 拒む: 覚えた誤り、図形の途中か、開いていないなら `State`
    /// - 後: 口が受けた図形と線の数 @kani(d2d_first_fault_stays) @kani(d2d_paths_open_once) @test(sake::guests d2dfact::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 開いていた口は、図形の無い閉じた道になる
    pub(super) fn close(&mut self) -> Result<(), Fault> {
        let Path::Open(drawing) = *self else { return Err(Fault::State) };
        let fault = drawing.fault.or(if drawing.inside { Some(Fault::State) } else { None });
        *self = Path::Closed(if fault.is_none() { Some(drawing.counts) } else { None });
        fault.map_or(Ok(()), Err)
    }

    /// GetFigureCount・GetSegmentCount の数。
    ///
    /// # 契約
    /// - 拒む: 誤り無く閉じていなければ `State`
    /// - 後: 閉じたときの数 @kani(d2d_paths_open_once) @test(sake::guests d2dfact::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    pub(super) const fn counts(&self) -> Result<Counts, Fault> {
        match self {
            Path::Closed(Some(counts)) => Ok(*counts),
            Path::New | Path::Open(_) | Path::Closed(None) => Err(Fault::State),
        }
    }
}
