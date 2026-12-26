//! 声の持つ効果の列と、拍の中で効果に音を通す頼み。

use sake_num::Clamped as _;
use sake_save::Save;

use crate::effects::{Object, Opened};
use crate::voice::VoiceId;

/// 列の一つの効果。
#[derive(Clone, Debug, PartialEq, Save)]
struct Seat {
    /// 持っている参照。
    #[save(1)]
    opened: Opened,
    /// 掛けるか。
    #[save(2)]
    enabled: bool,
    /// 次に音を通す前に渡すパラメータ。
    #[save(3)]
    asked: Option<Vec<u8>>,
}

/// 声の効果の列。
#[derive(Clone, Debug, Default, PartialEq, Save)]
pub struct Rack {
    /// 効果 (列の順)。
    #[save(1)]
    seats: Vec<Seat>,
}

impl Rack {
    /// 開いた効果と、初めに掛けるかの列。
    #[must_use]
    pub fn new(effects: impl IntoIterator<Item = (Opened, bool)>) -> Rack {
        Rack { seats: effects.into_iter().map(|(opened, enabled)| Seat { opened, enabled, asked: None }).collect() }
    }

    /// 効果が無いか。
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.seats.is_empty()
    }

    /// 持っている参照 (列の順)。
    #[must_use]
    pub fn opened(&self) -> Vec<Opened> {
        self.seats.iter().map(|seat| seat.opened).collect()
    }

    /// `at` 番の効果。
    fn seat(&self, at: u32) -> Option<&Seat> {
        self.seats.get(usize::clamped(at))
    }

    /// `at` 番の効果を変えるために借りる。
    fn seat_mut(&mut self, at: u32) -> Option<&mut Seat> {
        self.seats.get_mut(usize::clamped(at))
    }

    /// `at` 番の効果の持つ参照。
    #[must_use]
    pub fn effect(&self, at: u32) -> Option<Opened> {
        self.seat(at).map(|seat| seat.opened)
    }

    /// `at` 番の効果を掛けるか (GetEffectState)。
    #[must_use]
    pub fn enabled(&self, at: u32) -> Option<bool> {
        self.seat(at).map(|seat| seat.enabled)
    }

    /// `at` 番の効果を掛けるかを替える。
    pub(crate) fn switch(&mut self, at: u32, on: bool) {
        if let Some(seat) = self.seat_mut(at) {
            seat.enabled = on;
        }
    }

    /// `at` 番の効果に、次に音を通す前に渡すパラメータを置く。
    pub(crate) fn ask(&mut self, at: u32, parameters: Vec<u8>) {
        if let Some(seat) = self.seat_mut(at) {
            seat.asked = Some(parameters);
        }
    }

    /// `at` 番の効果に音を通す頼み。置いてあるパラメータは取り出す。
    pub(crate) fn job(&mut self, voice: VoiceId, at: u32, samples: Vec<f32>, silent: bool) -> Option<Job> {
        let seat = self.seat_mut(at)?;
        let parameters = seat.opened.parameters.zip(seat.asked.take());
        Some(Job { voice, at, effect: seat.opened.xapo, parameters, enabled: seat.enabled, silent, samples })
    }
}

/// 効果に音を通す頼み。呼ぶ側は、`parameters` があれば IXAPOParameters::SetParameters を呼んでから、IXAPO::Process を呼んで、
/// 結果を [`crate::engine::Engine::processed`] に渡す。
#[derive(Clone, Debug, PartialEq, Save)]
pub struct Job {
    /// 声。
    #[save(1)]
    pub voice: VoiceId,
    /// 列の何番の効果か。
    #[save(2)]
    pub at: u32,
    /// IXAPO。
    #[save(3)]
    pub effect: Object,
    /// 先に渡すパラメータと、渡し先の IXAPOParameters。
    #[save(4)]
    pub parameters: Option<(Object, Vec<u8>)>,
    /// Process の有効の引数。
    #[save(5)]
    pub enabled: bool,
    /// 入力の旗が XAPO_BUFFER_SILENT か。
    #[save(6)]
    pub silent: bool,
    /// 声のチャンネルの順に並んだ一拍の標本。
    #[save(7)]
    pub samples: Vec<f32>,
}
