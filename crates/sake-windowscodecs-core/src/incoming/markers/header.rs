//! 見出しの読み直しと、塊の読み越し。

use super::*;

impl Markers {
    /// ICC の塊を一つ目の読み手にまとめ、後の塊の読み手を無くす。
    ///
    /// # 契約
    /// - 後: ICC の塊の読み手は一つ @test(sake_windowscodecs_core::incoming::markers::tests::profiles::split_profiles_are_read_by_one_reader)
    pub(super) fn group(&mut self) {
        let mut kept: Vec<Segment> = Vec::new();
        let mut first = None;
        for segment in core::mem::take(&mut self.segments) {
            match first.and_then(|at: usize| kept.get_mut(at)) {
                Some(reader) if segment.profile => reader.later.push(Later { at: segment.at, len: segment.len }),
                Some(_) | None => {
                    if segment.profile {
                        first = Some(kept.len());
                    }
                    kept.push(segment);
                }
            }
        }
        self.segments = kept;
    }

    /// 今の番目の塊の読み手を作らない。
    ///
    /// # 契約
    /// - 後: その塊は読み手の並びに無い @test(sake_windowscodecs_core::incoming::markers::tests::failures_follow_windows)
    pub(super) fn unmade(&mut self) {
        if let Ok(at) = usize::try_from(self.segment)
            && at < self.segments.len()
        {
            self.segments.remove(at);
        }
    }

    /// 見出しの次の読み。
    ///
    /// # 契約
    /// - 後: 読みの呼び出し @test(sake_windowscodecs_core::incoming::markers::tests::a_jfif_and_a_comment_are_read_in_the_order_of_windows)
    pub(super) fn read(&mut self) -> Marked {
        let len = chunk(self.size);
        self.ask(Step::Read, Ask::Read { len })
    }

    /// 読み直した `bytes` を受ける。
    ///
    /// Windows は呼ばれたときの位置でなく流れの先頭を読み直す。先頭が呼ばれたときの位置でない流れは、先頭が JPEG でなければ
    /// 断る (実機で測った)。
    ///
    /// # 契約
    /// - 拒む: 初めの読みと違うバイトと、先頭でない位置の流れの先頭にある別の JPEG は `Unmeasured` @test(sake_windowscodecs_core::incoming::markers::tests::the_stream_is_read_again_from_its_start)
    /// - 後: 塊を読み越える @test(sake_windowscodecs_core::incoming::markers::tests::a_long_header_is_read_as_it_is_passed)
    pub(super) fn taken(&mut self, bytes: &[u8]) -> Marked {
        if self.base != 0 {
            return if bytes.starts_with(&[0xff, 0xd8]) { Marked::Unmeasured } else { Marked::Failed(BAD_IMAGE) };
        }
        let Ok(from) = usize::try_from(self.loaded) else { return Marked::Unmeasured };
        let known = self.head.get(from..);
        if !known.is_some_and(|known| known.starts_with(bytes)) {
            return Marked::Unmeasured;
        }
        let Ok(len) = u64::try_from(bytes.len()) else { return Marked::Unmeasured };
        self.loaded = self.loaded.saturating_add(len);
        self.scanned()
    }

    /// 読んだ所まで塊を読み越える。
    ///
    /// # 契約
    /// - 後: 塊を読み越えれば位置の問い合わせ、見出しを読み終えれば最初の塊の読み手か終わり @test(sake_windowscodecs_core::incoming::markers::tests::a_long_header_is_read_as_it_is_passed) @test(sake_windowscodecs_core::incoming::markers::tests::an_app14_segment_reads_the_header_again)
    pub(super) fn scanned(&mut self) -> Marked {
        if let Some(segment) = self.open() {
            return if self.loaded < segment.passed() { self.read() } else { self.ask(Step::Passed, Ask::Here) };
        }
        if self.loaded < self.end {
            return self.read();
        }
        if self.segments.is_empty() {
            return Marked::Done;
        }
        // APP14 の塊があると、Windows は読み手を作る前に見出しを先頭からもう一度読む (実機で測った)。
        if self.reread {
            self.reread = false;
            self.loaded = 0;
            return self.ask(Step::Reloading, Ask::Go { at: 0 });
        }
        if self.grouped {
            self.group();
        }
        self.segment = 0;
        self.ask(Step::Opened, Ask::Here)
    }
}
