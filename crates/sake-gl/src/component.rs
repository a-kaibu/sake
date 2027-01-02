//! 色と法線の成分の型ごとの倍率 (glColor3b や glNormal3s、kikizake の opengl の gap-forms-*・array-more-color-*、Windows 実機)。

use crate::number::narrow;

/// 単精度の 1/65535。
const SHORT_SCALE: f32 = 1.0 / 65535.0;
/// 32 ビットの整数の倍率 (2 の -32 乗より 4 ulp 大きい)。
pub(crate) const INT_SCALE: f32 = f32::from_bits(0x2f80_0004);
/// 8 ビットの汎用の属性の倍率 (単精度の 1/255)。
const BYTE_SCALE: f32 = 1.0 / 255.0;
/// 32 ビットの符号付きの汎用の属性の倍率 (2^-32)。
const TWO_TO_MINUS_32: f32 = f32::from_bits(0x2f80_0000);

/// ゲストの渡す成分の型。
pub trait Component: Copy {
    /// 色の成分。
    ///
    /// # 契約
    /// - 後: 整数は最も大きい値が 1 になる倍率を掛けた値、小数はそのまま @test(components_are_scaled_as_measured)
    fn color(self) -> f32;

    /// 法線の成分。
    ///
    /// # 契約
    /// - 後: 色と同じ。16 ビットの整数だけは倍精度で割って一度だけ丸める @test(components_are_scaled_as_measured)
    fn normal(self) -> f32 {
        self.color()
    }

    /// 汎用の属性の正規化した成分。
    ///
    /// # 契約
    /// - 後: 符号の付いた整数は最も大きい値で割って -1 で止めた値、ほかは色と同じ @test(components_are_scaled_as_measured)
    fn unit(self) -> f32 {
        self.color()
    }

    /// `glVertexAttrib4N*v` の成分。
    ///
    /// # 契約
    /// - 後: 8 ビットの符号付きは単精度の積、32 ビットの符号付きは単精度にした値の 2c+1 に 2^-32 を掛けた値、符号の無いものは 2^32-1 で割った値、ほかは色と同じ @test(components_are_scaled_as_measured)
    fn attribute(self) -> f32 {
        self.color()
    }

    /// 倍率を掛けない値。
    ///
    /// # 契約
    /// - 後: 最も近い単精度の値 @test(components_are_scaled_as_measured)
    fn number(self) -> f32;
}

impl Component for i8 {
    fn color(self) -> f32 {
        narrow((2.0 * f64::from(self) + 1.0) / 255.0)
    }

    fn attribute(self) -> f32 {
        (2.0 * f32::from(self) + 1.0) * BYTE_SCALE
    }

    fn unit(self) -> f32 {
        narrow((f64::from(self) / f64::from(i8::MAX)).max(-1.0))
    }

    fn number(self) -> f32 {
        f32::from(self)
    }
}

impl Component for u8 {
    fn color(self) -> f32 {
        narrow(f64::from(self) / 255.0)
    }

    fn number(self) -> f32 {
        f32::from(self)
    }
}

impl Component for i16 {
    fn color(self) -> f32 {
        (2.0 * f32::from(self) + 1.0) * SHORT_SCALE
    }

    fn normal(self) -> f32 {
        narrow((2.0 * f64::from(self) + 1.0) / 65535.0)
    }

    fn unit(self) -> f32 {
        narrow((f64::from(self) / f64::from(i16::MAX)).max(-1.0))
    }

    fn number(self) -> f32 {
        f32::from(self)
    }
}

impl Component for u16 {
    fn color(self) -> f32 {
        f32::from(self) * SHORT_SCALE
    }

    fn number(self) -> f32 {
        f32::from(self)
    }
}

impl Component for i32 {
    fn color(self) -> f32 {
        narrow(2.0 * f64::from(self.number()) + 1.0) * INT_SCALE
    }

    fn attribute(self) -> f32 {
        (2.0 * self.number() + 1.0) * TWO_TO_MINUS_32
    }

    fn unit(self) -> f32 {
        narrow((f64::from(self) / f64::from(i32::MAX)).max(-1.0))
    }

    fn number(self) -> f32 {
        narrow(f64::from(self))
    }
}

impl Component for u32 {
    fn color(self) -> f32 {
        narrow(f64::from(self)) * INT_SCALE
    }

    fn attribute(self) -> f32 {
        narrow(f64::from(self) / f64::from(u32::MAX))
    }

    fn number(self) -> f32 {
        narrow(f64::from(self))
    }
}

impl Component for f32 {
    fn color(self) -> f32 {
        self
    }

    fn number(self) -> f32 {
        self
    }
}

impl Component for f64 {
    fn color(self) -> f32 {
        narrow(self)
    }

    fn number(self) -> f32 {
        narrow(self)
    }
}

/// ゲストのメモリに小さい端の順で並ぶ成分の型。
pub trait Stored: Component {
    /// 一つの値のバイトの数。
    const SIZE: u32;

    /// 並んだバイトの値。
    ///
    /// # 契約
    /// - 後: 小さい端の順の値の並び @test(entries_come_back_as_measured)
    fn list(bytes: &[u8]) -> Vec<Self>;
}

impl Stored for f32 {
    const SIZE: u32 = 4;

    fn list(bytes: &[u8]) -> Vec<f32> {
        bytes.as_chunks().0.iter().map(|bytes| f32::from_le_bytes(*bytes)).collect()
    }
}

impl Stored for f64 {
    const SIZE: u32 = 8;

    fn list(bytes: &[u8]) -> Vec<f64> {
        bytes.as_chunks().0.iter().map(|bytes| f64::from_le_bytes(*bytes)).collect()
    }
}

impl Stored for i32 {
    const SIZE: u32 = 4;

    fn list(bytes: &[u8]) -> Vec<i32> {
        bytes.as_chunks().0.iter().map(|bytes| i32::from_le_bytes(*bytes)).collect()
    }
}

impl Stored for u32 {
    const SIZE: u32 = 4;

    fn list(bytes: &[u8]) -> Vec<u32> {
        bytes.as_chunks().0.iter().map(|bytes| u32::from_le_bytes(*bytes)).collect()
    }
}

impl Stored for u16 {
    const SIZE: u32 = 2;

    fn list(bytes: &[u8]) -> Vec<u16> {
        bytes.as_chunks().0.iter().map(|bytes| u16::from_le_bytes(*bytes)).collect()
    }
}

impl Stored for i8 {
    const SIZE: u32 = 1;

    fn list(bytes: &[u8]) -> Vec<i8> {
        bytes.iter().map(|byte| byte.cast_signed()).collect()
    }
}

impl Stored for u8 {
    const SIZE: u32 = 1;

    fn list(bytes: &[u8]) -> Vec<u8> {
        bytes.to_vec()
    }
}

impl Stored for i16 {
    const SIZE: u32 = 2;

    fn list(bytes: &[u8]) -> Vec<i16> {
        bytes.as_chunks().0.iter().map(|bytes| i16::from_le_bytes(*bytes)).collect()
    }
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    use super::Component;

    #[test]
    fn components_are_scaled_as_measured() {
        assert_eq!([0i8.color(), 127i8.color(), (-128i8).color(), 3u8.color()], [1.0 / 255.0, 1.0, -1.0, f32::from_bits(0x3c40_c0c1)]);
        assert_eq!([i16::MIN.color(), i16::MIN.normal(), 1i16.normal(), u16::MAX.color()], [-1.0, -1.0, (3.0f64 / 65535.0).normal(), 1.0]);
        assert_eq!([u32::MAX.color().to_bits(), 0i32.color().to_bits(), i32::MIN.color().to_bits(), 0x0100_0001i32.color().to_bits()], [0x3f80_0004, 0x2f80_0004, 0xbf80_0004, 0x3c00_0004]);
        assert_eq!([(-3i8).number(), 200u8.number(), (-300i16).number(), 40_000u16.number(), i32::MAX.number(), u32::MAX.number()], [-3.0, 200.0, -300.0, 40_000.0, 2_147_483_648.0, 4_294_967_296.0]);
        assert_eq!([0i8.unit(), (-128i8).unit(), 64i8.unit(), 255u8.unit()], [0.0, -1.0, (64.0f64 / 127.0).number(), 1.0]);
        assert_eq!([i16::MIN.unit(), 163i16.unit(), i32::MIN.unit(), i32::MAX.unit()], [-1.0, (163.0f64 / 32767.0).number(), -1.0, 1.0]);
        assert_eq!([0.1f64.color(), 0.1f32.color(), 0.1f64.number(), 0.1f32.number(), 0.1f32.normal()], [0.1; 5]);
        assert_eq!([(-16i8).attribute().to_bits(), 15i32.attribute().to_bits(), (-22i32).attribute().to_bits(), 120u32.attribute().to_bits()], [0xbdf8_f8fa, 0x31f8_0000, 0xb22c_0000, 0x32f0_0000]);
        assert_eq!([16_777_217i32.attribute().to_bits(), (-16_777_219i32).attribute().to_bits(), 16_777_217u32.attribute().to_bits(), u32::MAX.attribute().to_bits()], [0x3c00_0000, 0xbc00_0002, 0x3b80_0001, 0x3f80_0000]);
    }
}
