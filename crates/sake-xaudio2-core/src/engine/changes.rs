//! バッファの提出と、声の設定の変更・確定。

use crate::levels::Matrix;
use crate::pass::{Notice, Tell};
use crate::queue::{Buffer, Flush, Full, Joining};
use crate::voice::{Voice, VoiceId};
use super::*;

impl Engine {
    /// バッファを足す (SubmitSourceBuffer)。
    ///
    /// # Errors
    /// 列に空きが無ければ [`Full`]。
    pub fn submit(&mut self, voice: VoiceId, buffer: Buffer, caller: Caller, now: Time) -> Result<(), Full> {
        self.catch_up(now);
        let joining = if caller == Caller::Other && !self.halted { Joining::Later } else { Joining::Now };
        let Some(source) = self.voices.get_mut(&voice).and_then(Voice::source_mut) else { return Ok(()) };
        source.queue.submit(buffer, joining)?;
        if joining == Joining::Later {
            self.orders.push_back(Order { voice, change: Change::Join });
        }
        Ok(())
    }

    /// 声の変更を頼む。組があれば CommitChanges まで溜める。掃き出しをすぐ行う時は、知らせる OnBufferEnd を返す
    /// (戻ったら [`Engine::flush`] で続ける)。
    pub fn change(&mut self, voice: VoiceId, set: Option<OperationSet>, change: Change, caller: Caller, now: Time) -> Option<Tell> {
        self.catch_up(now);
        if let Some(set) = set {
            self.deferred.push(Deferred { set, voice, change });
            return None;
        }
        if self.halted || (caller == Caller::Sound && !change.waits()) {
            return self.act_now(voice, &change);
        }
        self.orders.push_back(Order { voice, change });
        None
    }

    /// 拍を待たずに変更を行う。止めたエンジンでは比もすぐ替わる。
    pub(super) fn act_now(&mut self, voice: VoiceId, change: &Change) -> Option<Tell> {
        let tell = self.act(voice, change);
        if self.halted && let Some(source) = self.voices.get_mut(&voice).and_then(Voice::source_mut) {
            source.pass_ratio();
        }
        tell
    }

    /// 止めたエンジンの声の掃き出しを、次に知らせる所まで進める。
    pub fn flush(&mut self, voice: VoiceId) -> Option<Tell> {
        self.act(voice, &Change::Flush)
    }

    /// 声に変更を行う。掃き出しは、知らせる受け手のあるバッファを外すごとに、その知らせを返す。
    pub(crate) fn act(&mut self, voice: VoiceId, change: &Change) -> Option<Tell> {
        loop {
            let found = self.voices.get_mut(&voice)?;
            match change {
                Change::Blend { to, gains } | Change::Matrix { to, gains } => {
                    if let Some(send) = found.sends.iter_mut().find(|send| send.to == *to) {
                        send.blend.ask(gains.clone());
                    }
                }
                Change::Unlinked => {}
                Change::Filter(filter) => found.next_filter = Some(*filter),
                Change::SendFilter { to, filter } => {
                    if let Some(send) = found.sends.iter_mut().find(|send| send.to == *to) {
                        send.next_filter = Some(*filter);
                    }
                }
                Change::Ratio(ratio) => found.source_mut()?.next_ratio = Some(*ratio),
                Change::Start => found.source_mut()?.running = true,
                Change::Stop => found.source_mut()?.running = false,
                Change::ExitLoop => found.source_mut()?.queue.exit_loop(),
                Change::Discontinuity => found.source_mut()?.queue.mark(),
                Change::Join => found.source_mut()?.queue.join(),
                Change::EffectSwitch { at, on } => found.rack.switch(*at, *on),
                Change::EffectParameters { at, bytes } => found.rack.ask(*at, bytes.clone()),
                Change::Flush => {
                    let source = found.source_mut()?;
                    let flush = if source.running { Flush::Waiting } else { Flush::All };
                    let context = source.queue.dropped(flush)?;
                    match source.listener {
                        Some(listener) => return Some(Tell { listener, notice: Notice::BufferEnd(context) }),
                        None => continue,
                    }
                }
            }
            return None;
        }
    }

    /// 組 `set` (`None` なら全て) の溜めた変更を、頼んだ順に行う所へ移す (CommitChanges)。
    pub fn commit(&mut self, set: Option<OperationSet>, caller: Caller, now: Time) {
        self.catch_up(now);
        let (due, kept) = std::mem::take(&mut self.deferred).into_iter().partition::<Vec<_>, _>(|entry| set.is_none_or(|set| entry.set == set));
        self.deferred = kept;
        for entry in due {
            if self.halted || (caller == Caller::Sound && entry.change == Change::ExitLoop) {
                // 掃き出しは組を取らないので、溜めた変更はどれも知らせを返さない。
                self.act_now(entry.voice, &entry.change);
            } else {
                self.orders.push_back(Order { voice: entry.voice, change: entry.change });
            }
        }
    }

    /// 声の音量を変える (SetVolume)。混ぜる声と主の声の音量は、そこへ送る声の側で掛かる。
    pub fn set_volume(&mut self, voice: VoiceId, volume: f32, set: Option<OperationSet>, caller: Caller, now: Time) {
        if self.voices.get(&voice).is_none_or(|found| found.volume == volume) {
            return;
        }
        self.catch_up(now);
        let Some(found) = self.voices.get_mut(&voice) else { return };
        let old = std::mem::replace(&mut found.volume, volume);
        let kept = same(&scaled(&found.levels, old), &scaled(&found.levels, volume));
        let mut links: Vec<(VoiceId, VoiceId)> = Vec::new();
        match found.source() {
            Some(_) if kept => {}
            Some(_) => {
                for send in &found.sends {
                    links.push((voice, send.to));
                }
            }
            None => {
                for (from, sender) in &self.voices {
                    for send in &sender.sends {
                        if send.to == voice {
                            links.push((*from, voice));
                        }
                    }
                }
            }
        }
        self.renew(links, set, caller, now);
    }

    /// 声のチャンネルごとの音量を変える (SetChannelVolumes)。`levels` は声のチャンネルの数だけある。
    pub fn set_levels(&mut self, voice: VoiceId, levels: Vec<f32>, set: Option<OperationSet>, caller: Caller, now: Time) {
        self.catch_up(now);
        let Some(found) = self.voices.get_mut(&voice) else { return };
        if levels.len() != usize::from(found.channels.count()) {
            return;
        }
        let own = if found.source().is_some() { found.volume } else { 1.0 };
        let old = std::mem::replace(&mut found.levels, levels);
        let links = if same(&scaled(&old, own), &scaled(&found.levels, own)) { Vec::new() } else { found.sends.iter().map(|send| (voice, send.to)).collect() };
        self.renew(links, set, caller, now);
    }

    /// 送りの列 `links` (送り手と送り先) へ、今の音量で作り直した音量を頼む。
    pub(super) fn renew(&mut self, links: Vec<(VoiceId, VoiceId)>, set: Option<OperationSet>, caller: Caller, now: Time) {
        for (from, to) in links {
            if let Some(gains) = self.gains(from, to) {
                self.change(from, set, Change::Blend { to, gains }, caller, now);
            }
        }
    }

    /// 声 `voice` の `to` への送りの、今の頼みで作った音量。
    pub(super) fn gains(&self, voice: VoiceId, to: VoiceId) -> Option<Vec<f32>> {
        let found = self.voices.get(&voice)?;
        found.blended(found.sends.iter().find(|send| send.to == to)?, self.voices.get(&to)?)
    }

    /// 送り `to` の行列を変える (SetOutputMatrix)。送り手と受け手のチャンネルの数の合わない行列と、無い送りは何もしない。
    pub fn set_matrix(&mut self, voice: VoiceId, to: VoiceId, matrix: Matrix, set: Option<OperationSet>, caller: Caller, now: Time) {
        let Some(into) = self.voices.get(&to).map(Voice::channels) else { return };
        let Some(found) = self.voices.get_mut(&voice) else { return };
        if matrix.from() != found.channels || matrix.to() != into {
            return;
        }
        let Some(send) = found.sends.iter_mut().find(|send| send.to == to) else { return };
        if send.matrix.as_ref().is_some_and(|old| same(old.gains(), matrix.gains())) {
            return;
        }
        send.matrix = Some(matrix);
        if let Some(gains) = self.gains(voice, to) {
            self.change(voice, set, Change::Matrix { to, gains }, caller, now);
        }
    }
}
