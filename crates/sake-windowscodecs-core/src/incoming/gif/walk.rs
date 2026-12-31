//! 流れをたどり始めて、呼び出しの答えを受ける側。

use sake_num::{Absent, OrAbsent as _};

use super::super::{Answer, Ask};
use super::bytes::{failed};
use super::loading::Loading;
use super::Seen;
use super::{Walk, Held, Inside, Stage, Step, Want, CONTROL, IMAGE, SCREEN, STREAM_READ, TEXT, WINDOW};

impl Walk {
    /// たどり始め。最初の呼び出しは流れの先頭への移動。
    ///
    /// # 契約
    /// - 後: 先頭への移動 @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    #[must_use]
    pub const fn new() -> (Self, Ask) {
        let walk = Self { stage: Stage::Start, position: 0, saved: 0, from: 0, window: Vec::new(), screen: Vec::new(), block: 0, control: None, descriptor: [0; 9], skipping: false, loading: None, seen: Seen::new() };
        (walk, Ask::Go { at: 0 })
    }

    /// 読み手の窓 `held` から、位置 `data` の画素を飛ばして次の絵へ向かう。窓が使えなければ、そこへ移って読み直す。
    ///
    /// # 契約
    /// - 後: 次の呼び出しか、結果 @test(sake_windowscodecs_core::incoming::gif::animation::tests::the_order_matches_windows)
    #[must_use]
    pub(super) fn onwards(screen: Vec<u8>, held: Held, data: u64, loading: bool) -> (Self, Step) {
        let (mut walk, Ask::Go { .. } | Ask::Here | Ask::Read { .. } | Ask::Back { .. } | Ask::Stat | Ask::Release | Ask::Query { .. } | Ask::AddRef) = Self::new();
        walk.screen = screen;
        walk.skipping = true;
        walk.loading = loading.then(|| Loading::new(false));
        if held.reaches(data) {
            walk.from = held.from;
            walk.window = held.window;
            walk.position = held.position;
        } else {
            walk.from = data;
            walk.position = u64::MAX;
        }
        let step = walk.look(Want::Length { at: data, label: IMAGE });
        (walk, step)
    }

    /// 直前の呼び出しの答え `answer` を受けて、次にすることを返す。
    ///
    /// # 契約
    /// - 後: 次の呼び出しか、結果 @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows) @test(sake_windowscodecs_core::incoming::gif::tests::every_failure_ends_the_walk)
    pub fn step(&mut self, answer: &Answer) -> Step {
        let stage = self.stage;
        if let Stage::Item(part, inside) = stage {
            return self.itemized(part, inside, answer);
        }
        if failed(answer.result) {
            return self.refused(stage, answer.result);
        }
        match stage {
            Stage::Start | Stage::Before | Stage::Head | Stage::After | Stage::Zero | Stage::Sized | Stage::End => self.prepared(stage, answer),
            Stage::Keep | Stage::Top | Stage::Screen if self.loading.is_some() => self.peeked(stage, answer),
            Stage::Keep | Stage::Top | Stage::Screen => self.headed(stage, answer),
            Stage::Restore { failed } if self.loading.is_some() => self.ask(Stage::Resume { failed }, Ask::Go { at: self.saved }),
            Stage::Resume { failed } | Stage::Restore { failed } => self.restored(failed),
            Stage::Seek(want) => {
                self.position = self.wanted(want);
                self.ask(Stage::Fill(want), Ask::Read { len: WINDOW })
            }
            Stage::Fill(want) => self.filled(want, answer),
            Stage::Gather(want) => self.gathered(want, answer),
            Stage::Here(inside) => {
                self.saved = answer.value;
                self.ask(Stage::Visit(inside), Ask::Go { at: self.block })
            }
            Stage::Visit(inside) => self.arrived(inside),
            Stage::TextPlace(inside) => self.ask(Stage::TextRead(inside), Ask::Read { len: TEXT }),
            Stage::TextRead(inside) => {
                self.advance(answer);
                self.ask(Stage::TextBack(inside), Ask::Back { at: self.block })
            }
            Stage::TextBack(inside) => {
                self.position = self.block;
                self.ask(Stage::Return(inside), Ask::Go { at: self.saved })
            }
            Stage::Return(inside) => {
                self.position = self.saved;
                if let Some(step) = self.returned(inside) {
                    return step;
                }
                self.visited(inside)
            }
            Stage::ControlPlace | Stage::ControlSeek | Stage::ControlRead | Stage::ControlBack => self.controlled(stage, answer),
            Stage::Item(part, inside) => self.itemized(part, inside, answer),
        }
    }

    /// 画面の見出しを読んで元の位置へ戻った後。
    ///
    /// # 契約
    /// - 後: 読めなければ断り、読めれば最初の塊 @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    fn restored(&mut self, failed: Option<u32>) -> Step {
        if let Some(result) = failed {
            return Step::Failed(result);
        }
        self.position = self.saved;
        self.begin()
    }

    /// 呼び出しが `result` で失敗した後。図形の制御の中身を読む呼び出しの失敗は、Windows では無視される。
    ///
    /// # 契約
    /// - 後: 断りか、無視して進む呼び出し @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    pub(super) fn refused(&mut self, stage: Stage, result: u32) -> Step {
        if let Some(step) = self.broke_off(stage) {
            return step;
        }
        match stage {
            Stage::ControlRead => self.restore_control(),
            Stage::ControlPlace | Stage::ControlSeek | Stage::ControlBack => self.skipped_control(),
            Stage::Screen if self.loading.is_some() => self.ask(Stage::Restore { failed: Some(result) }, Ask::Back { at: 0 }),
            Stage::Keep | Stage::Restore { .. } if self.loading.is_some() => self.ask(Stage::Resume { failed: Some(result) }, Ask::Go { at: self.saved }),
            Stage::Screen => self.ask(Stage::Restore { failed: Some(result) }, Ask::Back { at: self.saved }),
            Stage::Start
            | Stage::Before
            | Stage::Head
            | Stage::After
            | Stage::Zero
            | Stage::Sized
            | Stage::End
            | Stage::Keep
            | Stage::Top
            | Stage::Restore { .. }
            | Stage::Resume { .. }
            | Stage::Seek(_)
            | Stage::Fill(_)
            | Stage::Gather(_)
            | Stage::Here(_)
            | Stage::Visit(_)
            | Stage::TextPlace(_)
            | Stage::TextRead(_)
            | Stage::TextBack(_)
            | Stage::Return(_)
            | Stage::Item(..) => Step::Failed(result),
        }
    }

    /// 初めの窓を読んで大きさを聞き、読んだ終わりへ戻すまで。
    ///
    /// # 契約
    /// - 後: 次の呼び出し @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    pub(super) fn prepared(&mut self, stage: Stage, answer: &Answer) -> Step {
        match stage {
            Stage::Start => {
                self.position = 0;
                self.ask(Stage::Before, Ask::Here)
            }
            Stage::Before => self.ask(Stage::Head, Ask::Read { len: WINDOW }),
            Stage::Head => {
                self.window.clone_from(&answer.bytes);
                self.from = 0;
                self.advance(answer);
                self.ask(Stage::After, Ask::Here)
            }
            Stage::After => {
                self.saved = answer.value;
                self.ask(Stage::Zero, Ask::Go { at: 0 })
            }
            Stage::Zero => {
                self.position = 0;
                self.ask(Stage::Sized, Ask::Stat)
            }
            // OnLoad は大きさを聞いた後、先頭のまま画面の見出しを読む。
            Stage::Sized if self.loading.is_some() => self.ask(Stage::Keep, Ask::Here),
            Stage::Sized => self.ask(Stage::End, Ask::Go { at: self.saved }),
            Stage::End => {
                self.position = self.saved;
                self.ask(Stage::Keep, Ask::Here)
            }
            Stage::Keep
            | Stage::Top
            | Stage::Screen
            | Stage::Restore { .. }
            | Stage::Resume { .. }
            | Stage::Seek(_)
            | Stage::Fill(_)
            | Stage::Gather(_)
            | Stage::Here(_)
            | Stage::Visit(_)
            | Stage::TextPlace(_)
            | Stage::TextRead(_)
            | Stage::TextBack(_)
            | Stage::Return(_)
            | Stage::ControlPlace
            | Stage::ControlSeek
            | Stage::ControlRead
            | Stage::ControlBack
            | Stage::Item(..) => Step::Unmeasured,
        }
    }

    /// 画面の見出しを読み直す間。
    ///
    /// # 契約
    /// - 後: 次の呼び出し @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows) @test(sake_windowscodecs_core::incoming::gif::tests::every_failure_ends_the_walk)
    pub(super) fn headed(&mut self, stage: Stage, answer: &Answer) -> Step {
        if stage == Stage::Keep {
            self.saved = answer.value;
            return self.ask(Stage::Top, Ask::Back { at: 0 });
        }
        if stage == Stage::Top {
            self.position = 0;
            return self.ask(Stage::Screen, Ask::Read { len: SCREEN });
        }
        self.advance(answer);
        let whole = u32::try_from(answer.bytes.len()) == Ok(SCREEN);
        let failed = if whole { None } else { Some(STREAM_READ) };
        self.ask(Stage::Restore { failed }, Ask::Back { at: self.saved })
    }

    /// 窓を読み直した後。
    ///
    /// # 契約
    /// - 拒む: 要るバイトが読めなければ `Unmeasured` @test(sake_windowscodecs_core::incoming::gif::tests::unmeasured_shapes_stop)
    /// - 後: 次の呼び出し @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    pub(super) fn filled(&mut self, want: Want, answer: &Answer) -> Step {
        self.from = self.wanted(want);
        self.window.clone_from(&answer.bytes);
        self.advance(answer);
        if self.byte(self.from).is_none() {
            return self.ran_out(want).absent(Absent::Declined, Step::Unmeasured);
        }
        self.look(want)
    }

    /// 窓の残りに読み足した後。
    ///
    /// # 契約
    /// - 拒む: 要るバイトが揃わなければ `Unmeasured` @test(sake_windowscodecs_core::incoming::gif::tests::unmeasured_shapes_stop)
    /// - 後: 次の呼び出し @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    pub(super) fn gathered(&mut self, want: Want, answer: &Answer) -> Step {
        self.window.extend_from_slice(&answer.bytes);
        self.advance(answer);
        if self.from.saturating_add(self.held()) < self.wanted_end(want) {
            return self.ran_out(want).absent(Absent::Declined, Step::Unmeasured);
        }
        self.look(want)
    }

    /// 塊の始まりへ移った後。
    ///
    /// # 契約
    /// - 後: 文字の拡張は読み、ほかは戻る @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    pub(super) fn arrived(&mut self, inside: Inside) -> Step {
        self.position = self.block;
        if let Some(step) = self.listed(inside) {
            return step;
        }
        match inside {
            Inside::Text { .. } => self.ask(Stage::TextPlace(inside), Ask::Here),
            Inside::Skip { .. } | Inside::Control | Inside::Image => self.ask(Stage::Return(inside), Ask::Go { at: self.saved }),
        }
    }

    /// 図形の制御の中身を読む呼び出しの答えの後。
    ///
    /// # 契約
    /// - 後: 次の呼び出し @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    pub(super) fn controlled(&mut self, stage: Stage, answer: &Answer) -> Step {
        let data = self.block.saturating_add(3);
        if stage == Stage::ControlPlace {
            self.saved = answer.value;
            if data == self.position {
                return self.ask(Stage::ControlRead, Ask::Read { len: CONTROL });
            }
            return self.ask(Stage::ControlSeek, Ask::Back { at: data });
        }
        if stage == Stage::ControlSeek {
            self.position = data;
            return self.ask(Stage::ControlRead, Ask::Read { len: CONTROL });
        }
        if stage == Stage::ControlRead {
            self.advance(answer);
            self.control = answer.bytes.first_chunk().copied();
            return self.restore_control();
        }
        self.position = self.saved;
        self.skipped_control()
    }
}
