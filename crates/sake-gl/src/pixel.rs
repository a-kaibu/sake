//! 画像の並びと変え方の状態 (glPixelStore・glPixelTransfer・glPixelZoom、kikizake の opengl の other-calls-*・transfer-*、
//! Windows 実機)。

use sake_save::Save;
use crate::error::GlError;
use crate::names::gl_enum;
use crate::number::{nearest, truncated};

/// 行の並びの境 (GL_PACK_ALIGNMENT・GL_UNPACK_ALIGNMENT)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Alignment {
    /// 1 バイト。
    #[save(1)]
    One,
    /// 2 バイト。
    #[save(2)]
    Two,
    /// 4 バイト。
    #[save(3)]
    Four,
    /// 8 バイト。
    #[save(4)]
    Eight,
}

impl Alignment {
    /// バイト数 `value` の境。
    ///
    /// # 契約
    /// - 拒む: 1・2・4・8 でなければ [`GlError::InvalidValue`] @test(stores_are_checked)
    /// - 後: [`Alignment::bytes`] が `value` の境 @test(stores_are_checked)
    ///
    /// 篩型で絞らない: ゲストの渡すどの値でも
    pub const fn new(value: i32) -> Result<Alignment, GlError> {
        match value {
            1 => Ok(Alignment::One),
            2 => Ok(Alignment::Two),
            4 => Ok(Alignment::Four),
            8 => Ok(Alignment::Eight),
            _ => Err(GlError::InvalidValue),
        }
    }

    /// バイト数。
    ///
    /// # 契約
    /// - 後: 1・2・4・8 @test(stores_are_checked)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u32{bytes: 1 <= bytes && bytes <= 8})]
    pub const fn bytes(self) -> u32 {
        match self {
            Alignment::One => 1,
            Alignment::Two => 2,
            Alignment::Four => 4,
            Alignment::Eight => 8,
        }
    }
}

gl_enum! {
    /// glPixelStore の値。語は書くとき (GL_UNPACK_*) のもので、読むとき (GL_PACK_*) は 0x10 大きい。
    StoreValue {
        /// バイトの順を逆にするか。
        SwapBytes = 0xcf0,
        /// 一番下のビットから並べるか。
        LsbFirst = 0xcf1,
        /// 一行の画素の数 (0 なら画像の幅)。
        RowLength = 0xcf2,
        /// 飛ばす行。
        SkipRows = 0xcf3,
        /// 飛ばす画素。
        SkipPixels = 0xcf4,
        /// 行の境。
        Alignment = 0xcf5,
    }
}

/// glPixelStore に渡された値。真偽の値と大きさの値で、小数の読み方が違う。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Amount {
    /// 大きさとして読んだ値。
    #[save(1)]
    pub size: i32,
    /// 真偽として読んだ値。
    #[save(2)]
    pub truth: bool,
}

impl Amount {
    /// 整数の値 (glPixelStorei)。
    ///
    /// # 契約
    /// - 後: 大きさは同じ数、真偽は 0 でなければ真 @test(stores_are_checked)
    ///
    /// 篩型で絞らない: ゲストの渡すどの値でも
    #[must_use]
    pub const fn integer(value: i32) -> Amount {
        Amount { size: value, truth: value != 0 }
    }

    /// 単精度の値 (glPixelStoref)。
    ///
    /// # 契約
    /// - 後: 大きさは四捨五入した整数、真偽は 0 へ寄せた整数が 0 でなければ真 @test(stores_are_checked)
    ///
    /// 篩型で絞らない: ゲストの渡すどの値でも
    #[must_use]
    pub const fn single(value: f32) -> Amount {
        Amount { size: nearest(value), truth: truncated(value) != 0 }
    }
}

/// ゲストのメモリの画像の並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Store {
    /// バイトの順を逆にするか。
    #[save(1)]
    pub swap: bool,
    /// 一番下のビットから並べるか。
    #[save(2)]
    pub lsb_first: bool,
    /// 一行の画素の数 (0 なら画像の幅)。
    #[save(3)]
    pub row_length: u32,
    /// 飛ばす行。
    #[save(4)]
    pub skip_rows: u32,
    /// 飛ばす画素。
    #[save(5)]
    pub skip_pixels: u32,
    /// 行の境。
    #[save(6)]
    pub alignment: Alignment,
}

impl Store {
    /// 一画素が一ビットの画像の、行の初めのバイトから数えた画素 `at` の、バイトの中のビット。
    ///
    /// # 契約
    /// - 後: 上のビットからか、GL_*_LSB_FIRST なら下のビットから並べた一つのビット @test(bits_run_from_the_chosen_end)
    ///
    /// 篩型で絞らない: どの画素でも (8 で割った余りだけを使う)
    #[must_use]
    pub const fn bit(&self, at: usize) -> u8 {
        if self.lsb_first { 1 << (at & 7) } else { 0x80 >> (at & 7) }
    }

    /// 初めの並び。
    pub const START: Store = Store { swap: false, lsb_first: false, row_length: 0, skip_rows: 0, skip_pixels: 0, alignment: Alignment::Four };

    /// 値を変える。
    ///
    /// # 契約
    /// - 拒む: 負の数と、1・2・4・8 でない境は [`GlError::InvalidValue`] @test(stores_are_checked)
    /// - 後: その値だけが変わる。真偽は [`Amount::truth`]、大きさは [`Amount::size`] @test(stores_are_checked)
    /// - 変える: self
    /// - 失敗: 何も変えない @test(stores_are_checked)
    pub fn set(&mut self, which: StoreValue, value: Amount) -> Result<(), GlError> {
        let count = || u32::try_from(value.size).map_err(|_| GlError::InvalidValue);
        match which {
            StoreValue::SwapBytes => self.swap = value.truth,
            StoreValue::LsbFirst => self.lsb_first = value.truth,
            StoreValue::RowLength => self.row_length = count()?,
            StoreValue::SkipRows => self.skip_rows = count()?,
            StoreValue::SkipPixels => self.skip_pixels = count()?,
            StoreValue::Alignment => self.alignment = Alignment::new(value.size)?,
        }
        Ok(())
    }
}

/// 成分の倍率と足す値。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct ScaleBias {
    /// 倍率。
    #[save(1)]
    pub scale: f32,
    /// 足す値。
    #[save(2)]
    pub bias: f32,
}

impl ScaleBias {
    /// 変えない組。
    pub const NONE: ScaleBias = ScaleBias { scale: 1.0, bias: 0.0 };
}

gl_enum! {
    /// glPixelTransfer の値。
    TransferValue {
        /// 色の表を引くか。
        MapColor = 0xd10,
        /// ステンシルの表を引くか。
        MapStencil = 0xd11,
        /// 色の番号のずらすビット。
        IndexShift = 0xd12,
        /// 色の番号に足す数。
        IndexOffset = 0xd13,
        /// 赤の倍率。
        RedScale = 0xd14,
        /// 赤に足す値。
        RedBias = 0xd15,
        /// 緑の倍率。
        GreenScale = 0xd18,
        /// 緑に足す値。
        GreenBias = 0xd19,
        /// 青の倍率。
        BlueScale = 0xd1a,
        /// 青に足す値。
        BlueBias = 0xd1b,
        /// アルファの倍率。
        AlphaScale = 0xd1c,
        /// アルファに足す値。
        AlphaBias = 0xd1d,
        /// 奥行きの倍率。
        DepthScale = 0xd1e,
        /// 奥行きに足す値。
        DepthBias = 0xd1f,
    }
}

/// 画像の画素の変え方 (GL_PIXEL_MODE_BIT)。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct Transfer {
    /// 色の表を引くか。
    #[save(1)]
    pub map_color: bool,
    /// ステンシルの表を引くか。
    #[save(2)]
    pub map_stencil: bool,
    /// 色の番号のずらすビット。
    #[save(3)]
    pub index_shift: i32,
    /// 色の番号に足す数。
    #[save(4)]
    pub index_offset: i32,
    /// 赤・緑・青・アルファ。
    #[save(5)]
    pub color: [ScaleBias; 4],
    /// 奥行き。
    #[save(6)]
    pub depth: ScaleBias,
    /// 画像の拡大 (x と y)。
    #[save(7)]
    pub zoom: [f32; 2],
}

impl Transfer {
    /// 初めの変え方。
    pub const START: Transfer = Transfer { map_color: false, map_stencil: false, index_shift: 0, index_offset: 0, color: [ScaleBias::NONE; 4], depth: ScaleBias::NONE, zoom: [1.0; 2] };

    /// 値を変える。番号のずれと足す数は [`nearest`] の整数。
    ///
    /// # 契約
    /// - 後: その値だけが変わる @test(transfers_change_one_value)
    /// - 変える: self
    pub fn set(&mut self, which: TransferValue, value: f32) {
        let [red, green, blue, alpha] = &mut self.color;
        match which {
            TransferValue::MapColor => self.map_color = value != 0.0,
            TransferValue::MapStencil => self.map_stencil = value != 0.0,
            TransferValue::IndexShift => self.index_shift = nearest(value),
            TransferValue::IndexOffset => self.index_offset = nearest(value),
            TransferValue::RedScale => red.scale = value,
            TransferValue::RedBias => red.bias = value,
            TransferValue::GreenScale => green.scale = value,
            TransferValue::GreenBias => green.bias = value,
            TransferValue::BlueScale => blue.scale = value,
            TransferValue::BlueBias => blue.bias = value,
            TransferValue::AlphaScale => alpha.scale = value,
            TransferValue::AlphaBias => alpha.bias = value,
            TransferValue::DepthScale => self.depth.scale = value,
            TransferValue::DepthBias => self.depth.bias = value,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Alignment, Store, StoreValue, Transfer, TransferValue, Amount};
    use crate::error::GlError;

    #[test]
    fn stores_are_checked() {
        let mut store = Store::START;
        for which in [StoreValue::RowLength, StoreValue::SkipRows, StoreValue::SkipPixels, StoreValue::Alignment] {
            assert_eq!(store.set(which, Amount::integer(-1)), Err(GlError::InvalidValue));
        }
        assert_eq!((store.set(StoreValue::Alignment, Amount::integer(3)), store), (Err(GlError::InvalidValue), Store::START));
        for (which, value) in [(StoreValue::SwapBytes, -1), (StoreValue::LsbFirst, 5), (StoreValue::RowLength, 7), (StoreValue::SkipRows, 8), (StoreValue::SkipPixels, 9), (StoreValue::Alignment, 1)] {
            store.set(which, Amount::integer(value)).unwrap();
        }
        assert_eq!(store, Store { swap: true, lsb_first: true, row_length: 7, skip_rows: 8, skip_pixels: 9, alignment: Alignment::One });
        assert_eq!([1, 2, 4, 8].map(|bytes| Alignment::new(bytes).unwrap().bytes()), [1, 2, 4, 8]);
        // 2.5 は 3、-0.5 と 0.25 は 0 (other-calls-3)。
        assert_eq!([2.5, -0.5, 0.25, 1e20].map(|value| Amount::single(value).size), [3, -1, 0, i32::MIN]);
        assert_eq!([2.5, -0.5, 0.25, 1.0].map(|value| Amount::single(value).truth), [true, false, false, true]);
    }

    #[test]
    fn bits_run_from_the_chosen_end() {
        assert_eq!([0, 1, 7, 8].map(|at| Store::START.bit(at)), [0x80, 0x40, 1, 0x80]);
        assert_eq!([0, 9].map(|at| Store { lsb_first: true, ..Store::START }.bit(at)), [1, 2]);
    }

    #[test]
    fn transfers_change_one_value() {
        let mut states = TransferValue::ALL.iter().map(|which| {
            let mut transfer = Transfer::START;
            transfer.set(*which, 3.5);
            transfer
        }).collect::<Vec<_>>();
        assert_eq!((states[2].index_shift, states[3].index_offset), (4, 4));
        states.push(Transfer::START);
        // どの値も、違う一つの欄だけを変える。
        assert!(states.iter().enumerate().all(|(at, state)| states[..at].iter().all(|other| other != state)));
    }
}
