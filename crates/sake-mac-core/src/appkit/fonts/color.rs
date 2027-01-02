//! 色。

/// 色の成分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    /// 赤。
    Red,
    /// 緑。
    Green,
    /// 青。
    Blue,
    /// 不透明さ。
    Alpha,
}

/// sRGB の色。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Srgb {
    red: u64,
    green: u64,
    blue: u64,
    alpha: u64,
}

impl Srgb {
    /// 有限の成分の色。0 から 1 の外の値も拡張 sRGB としてそのまま持つ (測った形)。無限大と非数は測っていない。
    ///
    /// # 契約
    /// - 後: 成分は変えずに持つ @test(sake-mac-core appkit::fonts::tests::sizes_and_channels_are_kept)
    #[must_use]
    pub fn new(channels: [f64; 4]) -> Option<Self> {
        let [red, green, blue, alpha] = channels;
        channels.iter().all(|channel| channel.is_finite()).then(|| Self { red: red.to_bits(), green: green.to_bits(), blue: blue.to_bits(), alpha: alpha.to_bits() })
    }

    /// 0 から 1 の成分の、0 から 255 の値 (四捨五入。測った 0.25・0.5・0.75 は 64・128・191)。範囲の外は `None`。
    ///
    /// # 契約
    /// - 後: 255 分の n の成分は n @test(sake-mac-core appkit::fonts::tests::a_byte_channel_reads_back)
    #[must_use]
    pub fn byte(self, channel: Channel) -> Option<u8> {
        let value = f64::from_bits(self.bits(channel));
        if !(0.0..=1.0).contains(&value) {
            return None;
        }
        (0..=u8::MAX).find(|&byte| f64::from(byte) + 0.5 > value * 255.0)
    }

    /// 成分の倍精度のビット。
    #[must_use]
    pub const fn bits(self, channel: Channel) -> u64 {
        match channel {
            Channel::Red => self.red,
            Channel::Green => self.green,
            Channel::Blue => self.blue,
            Channel::Alpha => self.alpha,
        }
    }
}
