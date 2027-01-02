//! MIDI の流れで、後から鳴らし始めるホストに要る様子: チャンネルごとの音色・操作子・ピッチベンドと、押したままの音。

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_save::Save;

/// 続いている MIDI の様子。メッセージを、後のものが前のものを置き換える鍵で覚える。
#[derive(Debug, Default, PartialEq, Eq, Save)]
pub(super) struct Live {
    kept: BTreeMap<(u8, u8), Vec<u8>>,
}

impl Live {
    /// ホストへ渡したメッセージ `bytes`。
    ///
    /// # 契約
    /// - 後: 音色・ピッチベンド・圧力・操作子は最後の値、音は押したままのものだけを覚える @test(a_released_note_and_a_silenced_channel_are_forgotten)
    pub(super) fn note(&mut self, bytes: &[u8]) {
        let (Some(&status), data) = (bytes.first(), bytes.get(1).copied()) else { return };
        let channel = status & 0x0F;
        let key = data.absent(Absent::Omitted, 0);
        match status & 0xF0 {
            0x90 if bytes.get(2).is_some_and(|&velocity| velocity > 0) => {
                self.kept.insert((status, key), bytes.to_vec());
            }
            0x80 | 0x90 => {
                self.kept.remove(&(0x90 | channel, key));
            }
            0xB0 if key == 0x7B || key == 0x78 => {
                let sounding = 0x90 | channel;
                let mut keys = Vec::new();
                for &(status, key) in self.kept.keys() {
                    if status == sounding {
                        keys.push((status, key));
                    }
                }
                for key in keys {
                    self.kept.remove(&key);
                }
            }
            0xB0 => {
                self.kept.insert((status, key), bytes.to_vec());
            }
            0xA0 | 0xC0 | 0xD0 | 0xE0 => {
                self.kept.insert((status, 0), bytes.to_vec());
            }
            _ => {}
        }
    }

    /// 覚えているメッセージ: 操作子と音色を先に、音を後に。
    pub(super) fn messages(&self) -> Vec<Vec<u8>> {
        let mut first = Vec::new();
        let mut last = Vec::new();
        for (&(status, _), bytes) in &self.kept {
            if status & 0xF0 == 0x90 {
                last.push(bytes.clone());
            } else {
                first.push(bytes.clone());
            }
        }
        first.append(&mut last);
        first
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_released_note_and_a_silenced_channel_are_forgotten() {
        let mut live = Live::default();
        for message in [[0x90, 60, 9], [0x90, 62, 9], [0x80, 60, 0], [0x91, 60, 9], [0xB1, 0x7B, 0]] {
            live.note(&message);
        }
        live.note(&[0xC0, 5]);
        assert_eq!(live.messages(), vec![vec![0xC0, 5], vec![0x90, 62, 9]]);
    }
}
