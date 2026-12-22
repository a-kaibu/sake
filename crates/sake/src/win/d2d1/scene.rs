//! BeginDraw と EndDraw の間の決まり: 初めの誤りを覚えて Flush か EndDraw が返す (guest/d2dbegin.golden)。
//!
//! 描く順の規則だけを持ち、画素には触れない。描く方法は [`Scene::draws`] が `true` のときだけ描く。

/// D2DERR_WRONG_STATE。
pub(super) const WRONG_STATE: u32 = 0x8899_0001;
/// D2DERR_PUSH_POP_UNBALANCED。
pub(super) const UNBALANCED: u32 = 0x8899_0016;
/// 誤りが無いときの答え。
const FINE: u32 = 0;

/// 印 (D2D1_TAG 二つの 4 語)。
pub(super) type Tags = [u32; 4];

/// 覚えた初めの誤りと、そのときの印。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Fault {
    /// HRESULT。
    pub(super) code: u32,
    /// 誤りのときの印。
    pub(super) tags: Tags,
}

/// 描く一枚の状態。`C` は積んだ切り抜き。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Scene<C> {
    /// BeginDraw と EndDraw の間か。
    drawing: bool,
    /// 覚えた初めの誤り。
    fault: Option<Fault>,
    /// 積んだ切り抜き (後が内側)。
    clips: Vec<C>,
}

impl<C> Scene<C> {
    /// 何も描いていない状態。
    ///
    /// # 契約
    /// - 後: 描いている間でなく、誤りも切り抜きも無い @kani(d2d_first_error_ends_the_frame)
    pub(super) const fn new() -> Scene<C> {
        Scene { drawing: false, fault: None, clips: Vec::new() }
    }

    /// BeginDraw と EndDraw の間か。
    ///
    /// # 契約
    /// - 後: [`Scene::begin`] の後で [`Scene::end`] の前なら `true` @kani(d2d_first_error_ends_the_frame)
    pub(super) const fn drawing(&self) -> bool {
        self.drawing
    }

    /// 覚えた初めの誤り。
    ///
    /// # 契約
    /// - 拒む: 覚えていなければ `None`
    /// - 後: 覚えていれば、その HRESULT と印 @kani(d2d_first_error_ends_the_frame)
    pub(super) const fn fault(&self) -> Option<Fault> {
        self.fault
    }

    /// 積んだ切り抜き。
    ///
    /// # 契約
    /// - 後: 外側から内側への並び
    ///
    /// 篩型で絞らない: 切り抜きはどれでも (貸すだけ)
    #[flux_rs::spec(fn(&Self) -> &[C])]
    pub(super) fn clips(&self) -> &[C] {
        &self.clips
    }

    /// 印が `tags` のときの誤り `code` を覚える。
    ///
    /// # 契約
    /// - 後: 覚えた誤りが無ければ `code` と `tags` を覚え、あれば変えない @kani(d2d_first_error_ends_the_frame) @test(sake::guests d2dbegin::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (写すだけ)
    #[flux_rs::spec(fn(&mut Self, u32, [u32; 4]))]
    pub(super) fn record(&mut self, code: u32, tags: Tags) {
        self.fault.get_or_insert(Fault { code, tags });
    }

    /// 描く方法が描いてよいか。
    ///
    /// # 契約
    /// - 後: 描いている間でなければ D2DERR_WRONG_STATE を覚える。描いている間で誤りが無ければ `true` @kani(d2d_first_error_ends_the_frame) @test(sake::guests d2dbegin::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 印はどの値でも (写すだけ)
    #[flux_rs::spec(fn(&mut Self, [u32; 4]) -> bool)]
    pub(super) fn draws(&mut self, tags: Tags) -> bool {
        if !self.drawing {
            self.record(WRONG_STATE, tags);
        }
        self.drawing && self.fault.is_none()
    }

    /// BeginDraw。
    ///
    /// # 契約
    /// - 後: 描いている間になる。もう描いている間なら D2DERR_WRONG_STATE を覚える。前に覚えた誤りは残る @kani(d2d_first_error_ends_the_frame) @test(sake::guests d2dbegin::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 印はどの値でも (写すだけ)
    #[flux_rs::spec(fn(&mut Self, [u32; 4]))]
    pub(super) fn begin(&mut self, tags: Tags) {
        if self.drawing {
            self.record(WRONG_STATE, tags);
        }
        self.drawing = true;
    }

    /// 切り抜き `clip` を積む。
    ///
    /// # 契約
    /// - 前: [`Scene::draws`] が `true` @caller
    /// - 後: 一番内側に `clip` がある @test(sake::guests d2dbegin::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 切り抜きはどの値でも (写すだけ)
    #[flux_rs::spec(fn(&mut Self, C))]
    pub(super) fn push(&mut self, clip: C) {
        self.clips.push(clip);
    }

    /// 一番内側の切り抜きを外す。
    ///
    /// # 契約
    /// - 前: [`Scene::draws`] が `true` @caller
    /// - 拒む: 切り抜きが無ければ `None`
    /// - 後: 外した切り抜き。無ければ D2DERR_PUSH_POP_UNBALANCED を覚えて `None` @kani(d2d_first_error_ends_the_frame) @test(sake::guests d2dbegin::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 印はどの値でも (写すだけ)
    #[flux_rs::spec(fn(&mut Self, [u32; 4]) -> Option<C>)]
    pub(super) fn pop(&mut self, tags: Tags) -> Option<C> {
        let clip = self.clips.pop();
        if clip.is_none() {
            self.record(UNBALANCED, tags);
        }
        clip
    }

    /// Flush の答えと印。
    ///
    /// # 契約
    /// - 後: 覚えた誤りを返して、積んだ切り抜きと一緒に忘れる。無ければ、描いている間は 0 と印の 0、他は D2DERR_WRONG_STATE と `tags` @kani(d2d_first_error_ends_the_frame) @test(sake::guests d2dbegin::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 印はどの値でも (写すだけ)
    #[flux_rs::spec(fn(&mut Self, [u32; 4]) -> Fault)]
    pub(super) fn flush(&mut self, tags: Tags) -> Fault {
        let plain = if self.drawing { Fault { code: FINE, tags: [0; 4] } } else { Fault { code: WRONG_STATE, tags } };
        match self.fault.take() {
            Some(fault) => {
                self.clips.clear();
                fault
            }
            None => plain,
        }
    }

    /// EndDraw の答えと印。
    ///
    /// # 契約
    /// - 後: 描いている間でなくなり、積んだ切り抜きと覚えた誤りを忘れる。答えは [`Scene::flush`] と同じだが、誤りが無くて切り抜きが残っていれば D2DERR_PUSH_POP_UNBALANCED と `tags` @kani(d2d_first_error_ends_the_frame) @test(sake::guests d2dbegin::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 印はどの値でも (写すだけ)
    #[flux_rs::spec(fn(&mut Self, [u32; 4]) -> Fault)]
    pub(super) fn end(&mut self, tags: Tags) -> Fault {
        if !self.clips.is_empty() {
            self.record(UNBALANCED, tags);
        }
        self.clips.clear();
        let answer = self.flush(tags);
        self.drawing = false;
        answer
    }
}
