//! 要求の欄を読み、返事・出来事・誤りを書く。数の並びの順は、接続の始めにクライアントが選ぶ。

use sake_geom::{Point, Size};

/// 数のバイトの順。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Order {
    Little,
    Big,
}

/// 4 の倍数への詰め物の長さ。
pub(crate) const fn pad(length: usize) -> usize {
    length.wrapping_neg() & 3
}

impl Order {
    pub(crate) const fn u16(self, bytes: [u8; 2]) -> u16 {
        match self {
            Order::Little => u16::from_le_bytes(bytes),
            Order::Big => u16::from_be_bytes(bytes),
        }
    }

    /// この順で並べた 2 バイト。
    pub(crate) const fn u16_bytes(self, value: u16) -> [u8; 2] {
        match self {
            Order::Little => value.to_le_bytes(),
            Order::Big => value.to_be_bytes(),
        }
    }

    pub(crate) const fn u32(self, bytes: [u8; 4]) -> u32 {
        match self {
            Order::Little => u32::from_le_bytes(bytes),
            Order::Big => u32::from_be_bytes(bytes),
        }
    }
}

/// 要求の長さと欄の数が合わない (BadLength)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Short;

/// 要求の残りの欄。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Fields<'a> {
    order: Order,
    rest: &'a [u8],
}

impl<'a> Fields<'a> {
    pub(crate) const fn new(order: Order, rest: &'a [u8]) -> Fields<'a> {
        Fields { order, rest }
    }

    pub(crate) const fn order(&self) -> Order {
        self.order
    }

    pub(crate) fn array<const N: usize>(&mut self) -> Result<[u8; N], Short> {
        let (head, rest) = self.rest.split_first_chunk::<N>().ok_or(Short)?;
        self.rest = rest;
        Ok(*head)
    }

    pub(crate) fn u8(&mut self) -> Result<u8, Short> {
        self.array::<1>().map(|[byte]| byte)
    }

    pub(crate) fn u16(&mut self) -> Result<u16, Short> {
        let order = self.order;
        self.array().map(|bytes| order.u16(bytes))
    }

    pub(crate) fn u32(&mut self) -> Result<u32, Short> {
        let order = self.order;
        self.array().map(|bytes| order.u32(bytes))
    }

    pub(crate) fn i16(&mut self) -> Result<i16, Short> {
        self.u16().map(|value| i16::from_ne_bytes(value.to_ne_bytes()))
    }

    /// 二つの INT16 の位置。
    pub(crate) fn point(&mut self) -> Result<Point<i32>, Short> {
        Ok(Point { x: i32::from(self.i16()?), y: i32::from(self.i16()?) })
    }

    /// 二つの CARD16 の大きさ。
    pub(crate) fn size(&mut self) -> Result<Size<i32>, Short> {
        Ok(Size { width: i32::from(self.u16()?), height: i32::from(self.u16()?) })
    }

    pub(crate) fn skip(&mut self, count: usize) -> Result<(), Short> {
        self.bytes(count).map(|_| ())
    }

    pub(crate) fn bytes(&mut self, count: usize) -> Result<&'a [u8], Short> {
        let (head, rest) = self.rest.split_at_checked(count).ok_or(Short)?;
        self.rest = rest;
        Ok(head)
    }

    pub(crate) const fn remaining(&self) -> usize {
        self.rest.len()
    }

    /// 残りが詰め物 (3 バイトまで) だけであることを確かめる。
    pub(crate) const fn end(&self) -> Result<(), Short> {
        if self.rest.len() < 4 { Ok(()) } else { Err(Short) }
    }

    /// 欄が残っていないことを確かめる。
    pub(crate) const fn done(&self) -> Result<(), Short> {
        if self.rest.is_empty() { Ok(()) } else { Err(Short) }
    }
}

/// 書いていくバイト列。
#[derive(Debug)]
pub(crate) struct Writer {
    order: Order,
    bytes: Vec<u8>,
}

impl Writer {
    pub(crate) const fn new(order: Order) -> Writer {
        Writer { order, bytes: Vec::new() }
    }

    pub(crate) fn u8(mut self, value: u8) -> Writer {
        self.bytes.push(value);
        self
    }

    pub(crate) fn u16(mut self, value: u16) -> Writer {
        self.bytes.extend_from_slice(&match self.order {
            Order::Little => value.to_le_bytes(),
            Order::Big => value.to_be_bytes(),
        });
        self
    }

    pub(crate) fn u32(mut self, value: u32) -> Writer {
        self.bytes.extend_from_slice(&match self.order {
            Order::Little => value.to_le_bytes(),
            Order::Big => value.to_be_bytes(),
        });
        self
    }

    /// 符号のある 16 ビット。画面の座標は 16 ビットに収まる。
    pub(crate) fn i16(self, value: i32) -> Writer {
        let [low, high, ..] = value.to_le_bytes();
        self.u16(u16::from_le_bytes([low, high]))
    }

    pub(crate) fn zeros(mut self, count: usize) -> Writer {
        self.bytes.resize(self.bytes.len().saturating_add(count), 0);
        self
    }

    /// バイト列と、4 の倍数までの詰め物。
    pub(crate) fn padded(mut self, bytes: &[u8]) -> Writer {
        self.bytes.extend_from_slice(bytes);
        self.zeros(pad(bytes.len()))
    }

    pub(crate) fn raw(mut self, bytes: &[u8]) -> Writer {
        self.bytes.extend_from_slice(bytes);
        self
    }

    /// `length` まで 0 で埋める。
    pub(crate) fn filled(mut self, length: usize) -> Writer {
        if self.bytes.len() < length {
            self.bytes.resize(length, 0);
        }
        self
    }

    pub(crate) const fn len(&self) -> usize {
        self.bytes.len()
    }

    pub(crate) fn finish(self) -> Vec<u8> {
        self.bytes
    }
}
