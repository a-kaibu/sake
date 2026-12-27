//! トラックを一つの時間の順に合わせる。

use super::*;

/// トラックを読んだもの。
#[derive(Debug, Default)]
pub(super) struct Tracks {
    /// 終わりの印を除く最後の出来事の刻み。
    pub(super) last: u64,
    /// テンポの替わる所 (読んだ順)。
    pub(super) changes: Vec<Change>,
}

impl Tracks {
    /// 一つのトラックを終わりの印まで読む。
    ///
    /// # 契約
    /// - 拒む: 終わりの印が無い、状態の無いデータ、SMF に無い状態のバイト、3 バイトでないテンポなら `Broken` @test(broken_files_are_refused)
    /// - 後: `last` は前の値とこのトラックの最後の出来事の遅い方。テンポの替わる所を足す @test(lengths_follow_the_measured_rules)
    pub(super) fn read(&mut self, mut track: Cursor<'_>) -> Result<(), Unread> {
        let mut tick = 0_u64;
        let mut running = None;
        loop {
            tick = tick.saturating_add(u64::from(track.number()?));
            let [first] = track.array()?;
            match first {
                0xFF => {
                    let [kind] = track.array()?;
                    let len = track.number()?;
                    let body = track.take(usize::try_from(len).map_err(|_| Unread::Broken)?)?;
                    match (kind, body) {
                        (0x2F, _) => return Ok(()),
                        (0x51, &[a, b, c]) => self.changes.push(Change { tick, tempo: u32::from_be_bytes([0, a, b, c]) }),
                        (0x51, _) => return Err(Unread::Broken),
                        _ => {}
                    }
                }
                0xF0 | 0xF7 => {
                    let len = track.number()?;
                    track.take(usize::try_from(len).map_err(|_| Unread::Broken)?)?;
                }
                0x80..=0xEF => {
                    track.take(data_len(first))?;
                    running = Some(first);
                }
                0x00..=0x7F => {
                    let status = running.ok_or(Unread::Broken)?;
                    track.take(data_len(status).saturating_sub(1))?;
                }
                0xF1..=0xF6 | 0xF8..=0xFE => return Err(Unread::Broken),
            }
            self.last = self.last.max(tick);
        }
    }

    /// 最後の出来事の時刻。
    ///
    /// # 契約
    /// - 拒む: ナノ秒の u64 に収まらなければ `Unmeasured`
    /// - 後: 刻みを、そこでのテンポの長さで足し合わせた時刻 (SMPTE の時刻ならテンポによらない) @test(lengths_follow_the_measured_rules) @test(tempo_changes_add_up)
    pub(super) fn length(mut self, division: Division) -> Result<u64, Unread> {
        let over = Unread::Unmeasured(Gap::TooLong);
        let nanos = match division {
            Division::Second(rate) => self.last.checked_mul(1_000_000_000).ok_or(over)?.checked_div(u64::from(rate)).ok_or(over)?,
            Division::Quarter(parts) => {
                // 同じ刻みでは後で読んだものが残る。
                self.changes.sort_by_key(|change| change.tick);
                let mut at = Change { tick: 0, tempo: DEFAULT_TEMPO };
                let mut micros = 0_u64;
                for next in self.changes.into_iter().chain([Change { tick: self.last, tempo: 0 }]) {
                    let span = next.tick.saturating_sub(at.tick).checked_mul(u64::from(at.tempo)).ok_or(over)?;
                    micros = micros.checked_add(span).ok_or(over)?;
                    at = next;
                }
                micros.checked_mul(1000).ok_or(over)?.checked_div(u64::from(parts)).ok_or(over)?
            }
        };
        Ok(nanos)
    }
}
