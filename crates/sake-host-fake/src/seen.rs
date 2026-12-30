//! ホストに出た物の見方。

use super::*;

impl FakeHost {
    /// 時計を進めず、終端した要求も無いまま戻った [`Transfers::await_ready`] の数 (空回り)。
    ///
    /// # 契約
    /// - 後: 空回りした待ちの数 @test(unannounced_completions_give_the_same_run_without_idle_waits)
    #[must_use]
    pub const fn idle_awaits(&self) -> u64 {
        self.idle_awaits
    }

    /// 受けた音と画面 (受けた順に混ぜて)。
    ///
    /// # 契約
    /// - 後: 受けた音と画面 (受けた順に混ぜて) @test(the_fake_host_follows_the_model)
    #[must_use]
    pub fn outputs(&self) -> &[Output] {
        &self.outputs
    }

    /// 受けた音 (受けた順)。
    ///
    /// # 契約
    /// - 後: 受けた出力のうちの音 (受けた順) @test(the_fake_host_follows_the_model)
    #[must_use]
    pub fn sounds(&self) -> Vec<Sound> {
        let mut sounds = Vec::new();
        for output in &self.outputs {
            if let Output::Sound(sound) = output {
                sounds.push(sound.clone());
            }
        }
        sounds
    }

    /// 見せた画面 (受けた順)。
    ///
    /// # 契約
    /// - 後: 受けた出力のうちの画面 (受けた順) @test(the_fake_host_follows_the_model)
    #[must_use]
    pub fn frames(&self) -> Vec<Frame> {
        let mut frames = Vec::new();
        for output in &self.outputs {
            if let Output::Frame(frame) = output {
                frames.push(frame.clone());
            }
        }
        frames
    }

    /// 見せた枠 (受けた順)。
    ///
    /// # 契約
    /// - 後: 受けた出力のうちの枠 (受けた順) @test(the_fake_host_follows_the_model)
    #[must_use]
    pub fn borders(&self) -> Vec<Border> {
        let mut borders = Vec::new();
        for output in &self.outputs {
            if let Output::Border(border) = output {
                borders.push(Border::clone(border));
            }
        }
        borders
    }

    /// HTML の部品の変化 (受けた順)。
    ///
    /// # 契約
    /// - 後: 受けた出力のうちの HTML の部品の変化 (受けた順) @test(the_fake_host_follows_the_model)
    #[must_use]
    pub fn pages(&self) -> Vec<Page> {
        let mut pages = Vec::new();
        for output in &self.outputs {
            if let Output::Page(page) = output {
                pages.push(page.clone());
            }
        }
        pages
    }

    /// 音声の callback として、流れ `stream` の列から `out` を埋める。流れが無ければ `false`。
    ///
    /// # 契約
    /// - 後: 流れがあれば、その列の先頭から `out` を埋め (足りない分は無音) 真。無ければ何も書かず偽 @test(the_fake_host_follows_the_model)
    #[flux_rs::spec(fn(&mut Self, SoundStream, &mut [u8]) -> bool)]
    pub fn pull(&mut self, stream: SoundStream, out: &mut [u8]) -> bool {
        match self.rings.get_mut(&stream) {
            Some(ring) => {
                ring.pull(out);
                true
            }
            None => false,
        }
    }

    /// 流れの列 (取り出した後も、閉じた後も残る)。
    ///
    /// # 契約
    /// - 拒む: 開いたことの無い流れなら `None` @test(the_fake_host_follows_the_model)
    /// - 後: その流れの列 (取り出した後も閉じた後も残る) @test(the_fake_host_follows_the_model)
    #[must_use]
    pub fn ring(&self, stream: SoundStream) -> Option<&Ring> {
        self.rings.get(&stream)
    }
}
