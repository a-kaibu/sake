//! OnLoad の作成と、その後の数え直しで、塊ごとに流れから中身を読む呼び順。
//!
//! OnDemand と同じ塊のたどりで塊の始まりへ移った後、塊の中身を一つずつ流れから読んで、始まりへ戻る。作成は終わりの印までの絵を
//! 全部調べる。規則は Windows 実機で測った (docs/measured/windowscodecs.md の「ゲストの作った流れの GIF の OnLoad」)。

use sake_save::Save;

use super::super::{Answer, Ask};
use super::bytes::failed;
use super::stage::{Inside, Stage, Want};
use super::{Found, Held, Step, Walk, APPLICATION, IMAGE, SCREEN, STREAM_READ, TEXT};

#[cfg(test)]
mod tests;
mod listed;
mod parts;
mod unusual;

pub use listed::Listed;
use listed::listed;
pub use parts::Loaded;
pub use parts::Extent;
pub(super) use parts::Part;
pub(super) use parts::extension;
use parts::extent;
pub(super) use unusual::UNMEASURED_APPLICATION;

/// 絵の記述子の中身の長さ (区切りを除く)。
const DESCRIPTOR_READ: u32 = 9;
/// 絵が無いときの答え (WINCODEC_ERR_BADIMAGE)。
const NO_FRAME: u32 = 0x8898_2f62;

/// 塊の中身の読みの途中。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) struct Loading {
    /// 作成でたどっている。偽なら数え直し。
    creating: bool,
    /// 今の拡張の種類。
    label: u8,
    /// 今の拡張の小塊の、塊の始まりからの位置と長さ。終わりの 0 は長さ 0。
    subs: Vec<Extent>,
    /// 今の塊で読むもの。
    parts: Vec<Extent>,
    /// 読んでいる `parts` の番号。
    next: u32,
    /// 絵の記述子の読みの失敗。
    doom: Option<u32>,
    /// 読み終えた絵。
    frames: Vec<Found>,
    /// 今の塊で読んだバイト。
    raw: Vec<u8>,
    /// 今の塊の読みが失敗した。
    broken: bool,
    /// 読み終えた塊の中身。
    listed: Vec<Listed>,
}

impl Loading {
    /// 作成か数え直しの始め。
    ///
    /// # 契約
    /// - 後: 何も読んでいない @test(sake_windowscodecs_core::incoming::gif::loading::tests::the_order_matches_windows)
    pub(super) const fn new(creating: bool) -> Self {
        Self { creating, label: 0, subs: Vec::new(), parts: Vec::new(), next: 0, doom: None, frames: Vec::new(), raw: Vec::new(), broken: false, listed: Vec::new() }
    }
}

impl Walk {
    /// OnLoad の作成のたどり始め。
    ///
    /// # 契約
    /// - 後: 先頭への移動 @test(sake_windowscodecs_core::incoming::gif::loading::tests::the_order_matches_windows)
    #[must_use]
    pub fn loading() -> (Self, Ask) {
        let (mut walk, ask) = Self::new();
        walk.loading = Some(Loading::new(true));
        (walk, ask)
    }

    /// OnLoad の画面の見出しを読む呼び出しの答えの後。読めても読めなくても、窓の終わりへ移る。
    ///
    /// # 契約
    /// - 後: 次の呼び出し @test(sake_windowscodecs_core::incoming::gif::loading::tests::the_order_matches_windows)
    pub(super) fn peeked(&mut self, stage: Stage, answer: &Answer) -> Step {
        if stage == Stage::Keep {
            self.position = 0;
            return self.ask(Stage::Screen, Ask::Read { len: SCREEN });
        }
        self.advance(answer);
        let whole = u32::try_from(answer.bytes.len()) == Ok(SCREEN);
        let failed = if whole { None } else { Some(STREAM_READ) };
        self.ask(Stage::Restore { failed }, Ask::Back { at: 0 })
    }

    /// 塊の区切りへ進んだので、前の塊の小塊を忘れる。
    ///
    /// # 契約
    /// - 後: 小塊は空 @test(sake_windowscodecs_core::incoming::gif::loading::tests::the_order_matches_windows)
    pub(super) fn forget(&mut self) {
        if let Some(loading) = &mut self.loading {
            loading.subs.clear();
        }
    }

    /// 拡張の種類を見た。OnLoad は知らない種類の塊で終わる。
    ///
    /// # 契約
    /// - 後: OnLoad の知らない種類なら真 @test(sake_windowscodecs_core::incoming::gif::loading::tests::the_order_matches_windows)
    pub(super) const fn labelled(&mut self, label: u8) -> bool {
        let Some(loading) = self.loading.as_mut() else { return false };
        loading.label = label;
        !matches!(label, 0xf9 | 0xfe | 0xff | 0x01)
    }

    /// 小塊の長さ `len` を位置 `at` で読んだ。
    ///
    /// # 契約
    /// - 拒む: 一つ目が 11 バイトでないアプリの拡張は `Unmeasured` @test(sake_windowscodecs_core::incoming::gif::loading::tests::unmeasured_shapes_stop)
    /// - 後: 小塊を覚える @test(sake_windowscodecs_core::incoming::gif::loading::tests::the_order_matches_windows)
    pub(super) fn measured(&mut self, at: u64, label: u8, len: u8) -> Option<Step> {
        let block = self.block;
        let loading = self.loading.as_mut()?;
        if label == IMAGE {
            return None;
        }
        if label == 0xff && at == block.saturating_add(2) {
            return (len != APPLICATION).then_some(Step::Unmeasured);
        }
        loading.subs.push(extent(at.saturating_sub(block), u32::from(len)));
        None
    }

    /// 塊の始まりへ移った後、中身の読みを始める。
    ///
    /// # 契約
    /// - 後: 位置の問い合わせ @test(sake_windowscodecs_core::incoming::gif::loading::tests::the_order_matches_windows)
    pub(super) fn listed(&mut self, inside: Inside) -> Option<Step> {
        let loading = self.loading.as_mut()?;
        let parts: Vec<Extent> = match inside {
            Inside::Image => vec![extent(1, DESCRIPTOR_READ)],
            Inside::Control => vec![extent(3, 4)],
            Inside::Text { .. } => vec![extent(0, TEXT), extent(0, TEXT)],
            Inside::Skip { .. } => extension(loading.label, &loading.subs),
        };
        loading.parts = parts;
        loading.next = 0;
        loading.raw.clear();
        loading.broken = false;
        Some(self.ask(Stage::Item(Part::Place, inside), Ask::Here))
    }

    /// 今読むもの。
    ///
    /// # 契約
    /// - 拒む: 無ければ `None` @test(sake_windowscodecs_core::incoming::gif::loading::tests::the_order_matches_windows)
    fn part(&self) -> Option<Extent> {
        let loading = self.loading.as_ref()?;
        loading.parts.get(usize::try_from(loading.next).ok()?).copied()
    }

    /// 中身の読みの呼び出しの答えの後。
    ///
    /// # 契約
    /// - 後: 次の呼び出し @test(sake_windowscodecs_core::incoming::gif::loading::tests::the_order_matches_windows)
    pub(super) fn itemized(&mut self, part: Part, inside: Inside, answer: &Answer) -> Step {
        if failed(answer.result) {
            return self.dropped(part, inside, answer.result);
        }
        let Some(extent) = self.part() else { return Step::Unmeasured };
        let at = self.block.saturating_add(extent.at);
        match part {
            Part::Place if self.position != at => self.ask(Stage::Item(Part::Seek, inside), Ask::Back { at }),
            Part::Place => self.ask(Stage::Item(Part::Read, inside), Ask::Read { len: extent.len }),
            Part::Seek => {
                self.position = at;
                self.ask(Stage::Item(Part::Read, inside), Ask::Read { len: extent.len })
            }
            Part::Read => {
                self.advance(answer);
                if let Some(loading) = &mut self.loading {
                    loading.raw.extend_from_slice(&answer.bytes);
                }
                if inside == Inside::Control {
                    self.control = answer.bytes.first_chunk().copied();
                }
                let named = extent.at == 3 && self.loading.as_ref().is_some_and(|loading| loading.label == 0xff);
                if named && !self.named(&answer.bytes) {
                    return Step::Unmeasured;
                }
                self.ask(Stage::Item(Part::Back, inside), Ask::Back { at: self.block })
            }
            Part::Back => {
                self.position = self.block;
                let Some(loading) = self.loading.as_mut() else { return Step::Unmeasured };
                loading.next = loading.next.saturating_add(1);
                if usize::try_from(loading.next).is_ok_and(|next| next < loading.parts.len()) {
                    return self.ask(Stage::Item(Part::Place, inside), Ask::Here);
                }
                self.ask(Stage::Return(inside), Ask::Go { at: self.saved })
            }
        }
    }

    /// 中身の読みの呼び出しが `result` で失敗した後。残りは読まない。読みの失敗は塊の始まりへ戻ってから、ほかはすぐ元へ戻る。
    ///
    /// # 契約
    /// - 後: 戻しの呼び出し。絵の記述子の失敗は、戻った後で絵を足さない @test(sake_windowscodecs_core::incoming::gif::loading::tests::the_order_matches_windows)
    pub(super) fn dropped(&mut self, part: Part, inside: Inside, result: u32) -> Step {
        let Some(loading) = self.loading.as_mut() else { return Step::Unmeasured };
        if inside == Inside::Image {
            loading.doom = Some(result);
        }
        loading.broken = true;
        let kept = match usize::try_from(loading.next) {
            Ok(next) => next.saturating_add(1),
            Err(core::num::TryFromIntError { .. }) => usize::MAX,
        };
        loading.parts.truncate(kept);
        match part {
            Part::Read => self.ask(Stage::Item(Part::Back, inside), Ask::Back { at: self.block }),
            Part::Place | Part::Seek | Part::Back => self.ask(Stage::Return(inside), Ask::Go { at: self.saved }),
        }
    }

    /// 塊の始まりから元の位置へ戻った後。
    ///
    /// # 契約
    /// - 拒む: 数え直しの絵の記述子の失敗は `Unmeasured` @test(sake_windowscodecs_core::incoming::gif::loading::tests::unmeasured_shapes_stop)
    /// - 後: 次の塊か、絵の記述子か、作成の断りか終わり @test(sake_windowscodecs_core::incoming::gif::loading::tests::the_order_matches_windows)
    pub(super) fn returned(&mut self, inside: Inside) -> Option<Step> {
        let loading = self.loading.as_mut()?;
        if let Some(result) = loading.doom.take() {
            if !loading.creating {
                return Some(Step::Unmeasured);
            }
            if loading.frames.is_empty() {
                return Some(Step::Failed(result));
            }
            return Some(self.finish(false));
        }
        let raw = core::mem::take(&mut loading.raw);
        let block = if loading.broken { Listed::Unread } else { listed(inside, loading.label, &loading.parts, raw) };
        loading.listed.push(block);
        Some(match inside {
            Inside::Control => self.skipped_control(),
            Inside::Image => self.look(Want::Descriptor),
            Inside::Skip { next } | Inside::Text { next } => self.enter(next),
        })
    }

    /// 塊のたどりの呼び出しの失敗。作成で絵を一枚でも読んでいれば、そこで終える。
    ///
    /// # 契約
    /// - 後: 終わりか `None` @test(sake_windowscodecs_core::incoming::gif::loading::tests::the_order_matches_windows)
    pub(super) fn broke_off(&mut self, stage: Stage) -> Option<Step> {
        let walking = matches!(stage, Stage::Here(_) | Stage::Visit(_) | Stage::Return(_) | Stage::Seek(_) | Stage::Fill(_) | Stage::Gather(_));
        let loading = self.loading.as_ref()?;
        (walking && !loading.frames.is_empty()).then(|| self.finish(false))
    }

    /// 作成で一枚の絵を読み終えた。覚えて、画素の小塊の先へ進む。数え直しでは絵を返す。
    ///
    /// # 契約
    /// - 後: 次の呼び出しか、渡した絵 @test(sake_windowscodecs_core::incoming::gif::loading::tests::the_order_matches_windows)
    pub(super) fn framed(&mut self, mut found: Found) -> Result<Step, Found> {
        let Some(loading) = self.loading.as_mut().filter(|loading| loading.creating) else { return Err(found) };
        let data = found.data();
        self.window = core::mem::take(&mut found.window);
        loading.frames.push(found);
        self.control = None;
        self.skipping = true;
        Ok(self.look(Want::Length { at: data, label: IMAGE }))
    }

    /// たどり終える。`complete` は終わりの印か知らない塊を見た。
    ///
    /// # 契約
    /// - 後: 絵があれば作成の結果、無ければ断り。数え直しは終わり @test(sake_windowscodecs_core::incoming::gif::loading::tests::the_order_matches_windows)
    pub(super) fn finish(&mut self, complete: bool) -> Step {
        let Some(loading) = self.loading.as_mut() else { return Step::Ended };
        if !loading.creating {
            return Step::Ended;
        }
        let mut frames = core::mem::take(&mut loading.frames).into_iter();
        let Some(first) = frames.next() else { return if complete { Step::Failed(NO_FRAME) } else { Step::Unmeasured } };
        let used = if complete { self.block.saturating_add(1) } else { u64::MAX };
        let held = Held { from: self.from, window: core::mem::take(&mut self.window), position: self.position, used };
        let listed = complete.then(|| core::mem::take(&mut loading.listed));
        Step::Loaded(Box::new(Loaded { first, later: frames.collect(), held, counted: complete, listed }))
    }
}
