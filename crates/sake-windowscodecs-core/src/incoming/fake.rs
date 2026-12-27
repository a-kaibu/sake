//! 試験の流れ: 読みと移動に答える。

use super::{Answer, Ask};

/// 中身と今の位置を持ち、呼び順を記録する流れ。
pub(super) struct Fake<'d> {
    data: &'d [u8],
    at: usize,
    /// 呼ばれた順。
    pub(super) log: Vec<String>,
}

impl<'d> Fake<'d> {
    /// 中身 `data` の先頭の流れ。
    pub(super) const fn new(data: &'d [u8]) -> Self {
        Self { data, at: 0, log: Vec::new() }
    }

    /// 移動か読みの答え。
    pub(super) fn answer(&mut self, ask: &Ask) -> Answer {
        let mut answer = Answer::default();
        match *ask {
            Ask::Go { at } => {
                self.at = usize::try_from(at).unwrap();
                self.log.push(format!("s0:{at}"));
            }
            Ask::Read { len } => {
                let end = self.data.len().min(self.at.saturating_add(usize::try_from(len).unwrap()));
                answer.bytes = self.data[self.at.min(end)..end].to_vec();
                self.at = end;
                self.log.push(format!("r{len}"));
            }
            Ask::Here => {
                answer.value = u64::try_from(self.at).unwrap();
                self.log.push("s1:0".to_owned());
            }
            Ask::Back { at } => {
                self.at = usize::try_from(at).unwrap();
                self.log.push(format!("s0:{at}n"));
            }
            Ask::Stat => {
                answer.value = u64::try_from(self.data.len()).unwrap();
                self.log.push("stat1".to_owned());
            }
            Ask::Query { .. } | Ask::AddRef | Ask::Release => panic!("{ask:?}"),
        }
        answer
    }

    /// 今の位置。
    pub(super) fn position(&self) -> u64 {
        u64::try_from(self.at).unwrap()
    }

    /// 呼ばれた順を一行にする。
    pub(super) fn trace(&self) -> String {
        self.log.join(" ")
    }
}
