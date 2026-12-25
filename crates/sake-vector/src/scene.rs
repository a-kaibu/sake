//! BeginDraw と EndDraw の間の決まり: 初めの誤りを覚えて Flush か EndDraw が返す (guest/d2dbegin.golden)。
//!
//! 描く順の規則だけを持ち、画素には触れない。描く方法は [`Scene::draws`] が `true` のときだけ描く。

use sake_save::Save;

#[cfg(kani)]
mod proofs;

/// D2DERR_WRONG_STATE。
pub const WRONG_STATE: u32 = 0x8899_0001;
/// D2DERR_PUSH_POP_UNBALANCED。
pub const UNBALANCED: u32 = 0x8899_0016;
/// 誤りが無いときの答え。
const FINE: u32 = 0;

/// 印 (D2D1_TAG 二つの 4 語)。
pub type Tags = [u32; 4];

/// 覚えた初めの誤りと、そのときの印。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Fault {
    /// HRESULT。
    #[save(1)]
    pub code: u32,
    /// 誤りのときの印。
    #[save(2)]
    pub tags: Tags,
}

/// 描く一枚の状態。`C` は積んだ切り抜き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Scene {
    /// BeginDraw と EndDraw の間か。
    #[save(1)]
    drawing: bool,
    /// 覚えた初めの誤り。
    #[save(2)]
    fault: Option<Fault>,
    /// この一枚で積んだ切り抜きの数。
    #[save(3)]
    depth: usize,
}

impl Default for Scene {
    fn default() -> Self {
        Self::new()
    }
}

impl Scene {
    /// 何も描いていない状態。
    ///
    /// # 契約
    /// - 後: 描いている間でなく、誤りも切り抜きも無い @kani(d2d_first_error_ends_the_frame)
    #[must_use]
    pub const fn new() -> Scene {
        Scene { drawing: false, fault: None, depth: 0 }
    }

    /// BeginDraw と EndDraw の間か。
    ///
    /// # 契約
    /// - 後: [`Scene::begin`] の後で [`Scene::end`] の前なら `true` @kani(d2d_first_error_ends_the_frame)
    #[must_use]
    pub const fn drawing(&self) -> bool {
        self.drawing
    }

    /// 覚えた初めの誤り。
    ///
    /// # 契約
    /// - 拒む: 覚えていなければ `None`
    /// - 後: 覚えていれば、その HRESULT と印 @kani(d2d_first_error_ends_the_frame)
    #[must_use]
    pub const fn fault(&self) -> Option<Fault> {
        self.fault
    }

    /// この一枚で積んだ切り抜きの数。
    ///
    /// # 契約
    /// - 後: 積んだ数から外した数を引いた数 @kani(d2d_first_error_ends_the_frame)
    ///
    /// 篩型で絞らない: 数はどの値でも (写すだけ)
    #[must_use]
    pub const fn depth(&self) -> usize {
        self.depth
    }

    /// 印が `tags` のときの誤り `code` を覚える。
    ///
    /// # 契約
    /// - 後: 覚えた誤りが無ければ `code` と `tags` を覚え、あれば変えない @kani(d2d_first_error_ends_the_frame) @test(sake::guests d2dbegin::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (写すだけ)
    #[flux_rs::spec(fn(&mut Self, u32, [u32; 4]))]
    pub fn record(&mut self, code: u32, tags: Tags) {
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
    pub fn draws(&mut self, tags: Tags) -> bool {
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
    pub fn begin(&mut self, tags: Tags) {
        if self.drawing {
            self.record(WRONG_STATE, tags);
        }
        self.drawing = true;
    }

    /// 切り抜きを一つ積む。
    ///
    /// # 契約
    /// - 前: [`Scene::draws`] が `true` @caller
    /// - 後: [`Scene::depth`] が一つ増える @kani(d2d_first_error_ends_the_frame) @test(sake::guests d2dbegin::the_default_host_matches_windows)
    /// - 変える: self
    pub const fn push(&mut self) {
        self.depth = self.depth.saturating_add(1);
    }

    /// 一番内側の切り抜きを外す。
    ///
    /// # 契約
    /// - 前: [`Scene::draws`] が `true` @caller
    /// - 後: 外せば `true`。この一枚で積んだ物が無ければ D2DERR_PUSH_POP_UNBALANCED を覚えて `false` @kani(d2d_first_error_ends_the_frame) @test(sake::guests d2dbegin::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 印はどの値でも (写すだけ)
    #[flux_rs::spec(fn(&mut Self, [u32; 4]) -> bool)]
    pub fn pop(&mut self, tags: Tags) -> bool {
        let Some(depth) = self.depth.checked_sub(1) else {
            self.record(UNBALANCED, tags);
            return false;
        };
        self.depth = depth;
        true
    }

    /// Flush の答えと印。
    ///
    /// # 契約
    /// - 後: 覚えた誤りを返して、積んだ切り抜きと一緒に忘れる。無ければ、描いている間は 0 と印の 0、他は D2DERR_WRONG_STATE と `tags` @kani(d2d_first_error_ends_the_frame) @test(sake::guests d2dbegin::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 印はどの値でも (写すだけ)
    #[flux_rs::spec(fn(&mut Self, [u32; 4]) -> Fault)]
    pub const fn flush(&mut self, tags: Tags) -> Fault {
        let plain = if self.drawing { Fault { code: FINE, tags: [0; 4] } } else { Fault { code: WRONG_STATE, tags } };
        match self.fault.take() {
            Some(fault) => {
                self.depth = 0;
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
    pub fn end(&mut self, tags: Tags) -> Fault {
        if self.depth != 0 {
            self.record(UNBALANCED, tags);
        }
        self.depth = 0;
        let answer = self.flush(tags);
        self.drawing = false;
        answer
    }
}
