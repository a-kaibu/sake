//! 流れの呼び出しの答えを受けて、塊と項目を順に進める。

use super::*;

impl Markers {
    /// 直前の呼び出しの答えを受けて、次にすることを返す。
    ///
    /// # 契約
    /// - 拒む: 短い読みと、二度目以降の読み直しの失敗は `Unmeasured` @test(sake_windowscodecs_core::incoming::markers::tests::failures_follow_windows)
    /// - 後: 次の呼び出し、終わり、断りのどれか @test(sake_windowscodecs_core::incoming::markers::tests::a_jfif_and_a_comment_are_read_in_the_order_of_windows) @test(sake_windowscodecs_core::incoming::markers::tests::failures_follow_windows)
    pub fn step(&mut self, answer: &Answer) -> Marked {
        if answer.result & 0x8000_0000 != 0 {
            return self.failed(answer.result);
        }
        match self.step {
            Step::Rewound | Step::Reloading => self.read(),
            Step::Read => if answer.bytes.is_empty() { Marked::Unmeasured } else { self.taken(&answer.bytes) },
            Step::Passed => self.probe(0),
            Step::Probing { index } => self.probed(index, answer),
            Step::Opened => {
                self.saved = answer.value;
                self.piece = 0;
                self.ask(Step::Placed, Ask::Here)
            }
            Step::Placed => {
                self.part = 0;
                match self.current() {
                    Some((goes, Piece::Read(spans))) => match spans.first() {
                        Some(span) => {
                            let ask = if goes { Ask::Go { at: span.at } } else { Ask::Back { at: span.at } };
                            self.ask(Step::Moved, ask)
                        }
                        None => Marked::Unmeasured,
                    },
                    Some((_, Piece::Empty)) => self.ask(Step::Returned, Ask::Back { at: self.saved }),
                    Some((_, Piece::End)) | None => Marked::Unmeasured,
                }
            }
            Step::Moved => match self.span() {
                Some(span) => self.ask(Step::Taken, Ask::Read { len: span.len }),
                None => Marked::Unmeasured,
            },
            Step::Taken => match self.span() {
                Some(span) if u32::try_from(answer.bytes.len()) == Ok(span.len) => {
                    self.part = self.part.saturating_add(1);
                    match self.span() {
                        Some(next) => self.ask(Step::Moved, Ask::Back { at: next.at }),
                        None => self.ask(Step::Returned, Ask::Back { at: self.saved }),
                    }
                }
                Some(_) | None => Marked::Unmeasured,
            },
            Step::Returned => self.returned(),
            Step::Left => {
                self.segment = self.segment.saturating_add(1);
                if self.open().is_some() { self.ask(Step::Opened, Ask::Here) } else { Marked::Done }
            }
            Step::Abandoned { result, left } => self.abandoned(result, left),
        }
    }

    /// 直前の呼び出しが `result` で失敗した後、次にすることを返す。
    ///
    /// # 契約
    /// - 拒む: 二度目以降の読み直しと、二つ目以降の範囲の失敗は `Unmeasured` @test(sake_windowscodecs_core::incoming::markers::tests::failures_follow_windows)
    /// - 後: 塊を読み越えた後の位置の失敗は、その塊の読み手が作られないだけ。ほかは流れを戻してから断る @test(sake_windowscodecs_core::incoming::markers::tests::failures_follow_windows)
    pub(super) fn failed(&mut self, result: u32) -> Marked {
        match self.step {
            Step::Rewound | Step::Opened | Step::Left => Marked::Failed(result),
            Step::Read => if self.loaded == 0 && self.segment == 0 { Marked::Failed(BAD_IMAGE) } else { Marked::Unmeasured },
            Step::Reloading | Step::Probing { .. } => Marked::Unmeasured,
            Step::Passed => {
                self.unmade();
                self.scanned()
            }
            Step::Placed | Step::Moved | Step::Taken | Step::Returned if self.resume().is_some() => self.skip(),
            Step::Placed | Step::Returned => self.abandon(result, 1),
            Step::Moved | Step::Taken => if self.part > 0 { Marked::Unmeasured } else { self.abandon(result, 2) },
            Step::Abandoned { result, left } => self.abandoned(result, left),
        }
    }

    /// 今の項目の呼び出しが失敗しても断らないなら、次に読む項目の番目。
    ///
    /// # 契約
    /// - 後: Photoshop の塊の欄の読みだけ @test(sake_windowscodecs_core::incoming::markers::tests::applications::failures_in_photoshop_fields_are_passed_over)
    pub(super) fn resume(&self) -> Option<u32> {
        let plan = self.open()?.photoshop.as_ref()?;
        let at = usize::try_from(self.piece.checked_sub(2)?).ok()?;
        plan.reads.get(at)?.resume.map(|next| next.saturating_add(2))
    }

    /// 失敗した項目を残して、次に読む項目へ進む。移った後なら覚えた位置へ戻ってから進む。
    ///
    /// # 契約
    /// - 後: 戻りか次の項目の呼び出し @test(sake_windowscodecs_core::incoming::markers::tests::applications::failures_in_photoshop_fields_are_passed_over) @test(sake::guests wicjpgphf::the_default_host_matches_windows)
    pub(super) fn skip(&mut self) -> Marked {
        let Some(next) = self.resume() else { return Marked::Unmeasured };
        self.piece = next.saturating_sub(1);
        if matches!(self.step, Step::Moved | Step::Taken) { self.ask(Step::Returned, Ask::Back { at: self.saved }) } else { self.returned() }
    }

    /// 項目の後の戻りを終えて、次の項目か読み手の終わりへ進む。
    ///
    /// # 契約
    /// - 後: 次の項目の位置の問い合わせか、読み手の終わりの戻りか、断り @test(sake_windowscodecs_core::incoming::markers::tests::a_jfif_and_a_comment_are_read_in_the_order_of_windows)
    pub(super) fn returned(&mut self) -> Marked {
        self.piece = self.piece.saturating_add(1);
        match self.current() {
            Some((_, Piece::Read(_) | Piece::Empty)) => self.ask(Step::Placed, Ask::Here),
            Some((_, Piece::End)) => match self.open().and_then(Segment::failure) {
                Some(result) => self.abandon(result, 1),
                None => self.ask(Step::Left, Ask::Back { at: self.saved }),
            },
            None => Marked::Unmeasured,
        }
    }

    /// 読み越えた塊の先の読みの `index` 番目を呼ぶ。読み終えれば次の塊へ進む。
    ///
    /// # 契約
    /// - 後: 先の読みの呼び出しか、次の塊 @test(sake_windowscodecs_core::incoming::markers::tests::profiles::app2_and_app13_are_read_as_they_are_passed)
    pub(super) fn probe(&mut self, index: u32) -> Marked {
        let ask = self.open().and_then(|segment| segment.probed(index, self.saved));
        if let Some(ask) = ask {
            return self.ask(Step::Probing { index }, ask);
        }
        self.segment = self.segment.saturating_add(1);
        self.scanned()
    }

    /// 先の読みの `index` 番目の答えを受ける。
    ///
    /// # 契約
    /// - 拒む: 短い読みは `Unmeasured` @test(sake_windowscodecs_core::incoming::markers::tests::profiles::app2_and_app13_are_read_as_they_are_passed)
    /// - 後: 次の呼び出し @test(sake_windowscodecs_core::incoming::markers::tests::profiles::app2_and_app13_are_read_as_they_are_passed)
    pub(super) fn probed(&mut self, index: u32, answer: &Answer) -> Marked {
        if index == 0 {
            self.saved = answer.value;
        }
        if let Some(Ask::Read { len }) = self.open().and_then(|segment| segment.probed(index, self.saved))
            && u32::try_from(answer.bytes.len()) != Ok(len)
        {
            return Marked::Unmeasured;
        }
        self.probe(index.saturating_add(1))
    }

    /// 今の番目の塊。
    ///
    /// # 契約
    /// - 拒む: 塊が尽きれば `None` @test(sake_windowscodecs_core::incoming::markers::tests::a_jfif_and_a_comment_are_read_in_the_order_of_windows)
    /// - 後: その塊 @test(sake_windowscodecs_core::incoming::markers::tests::a_jfif_and_a_comment_are_read_in_the_order_of_windows)
    pub(super) fn open(&self) -> Option<&Segment> {
        usize::try_from(self.segment).ok().and_then(|at| self.segments.get(at))
    }

    /// 今の項目と、それが移った位置を受け取るか。
    ///
    /// # 契約
    /// - 拒む: 塊が尽きれば `None` @test(sake_windowscodecs_core::incoming::markers::tests::a_jfif_and_a_comment_are_read_in_the_order_of_windows)
    /// - 後: その項目 @test(sake_windowscodecs_core::incoming::markers::tests::a_jfif_and_a_comment_are_read_in_the_order_of_windows)
    pub(super) fn current(&self) -> Option<(bool, Piece)> {
        let segment = self.open()?;
        Some((segment.goes(self.piece), segment.piece(self.piece)))
    }

    /// 今の項目の、今の範囲。
    ///
    /// # 契約
    /// - 拒む: 範囲が尽きれば `None` @test(sake_windowscodecs_core::incoming::markers::tests::profiles::split_profiles_are_read_by_one_reader)
    /// - 後: その範囲 @test(sake_windowscodecs_core::incoming::markers::tests::profiles::split_profiles_are_read_by_one_reader)
    pub(super) fn span(&self) -> Option<Stretch> {
        let (_, Piece::Read(spans)) = self.current()? else { return None };
        usize::try_from(self.part).ok().and_then(|at| spans.get(at)).copied()
    }
}
