//! 分けた URL を URL_COMPONENTS とバッファに書く。

use sake_winapi::encoding::Encoding;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;
use sake_num::{Absent, OrAbsent as _};

use super::read::{Parts, Slot, field, pointer_bytes, replaced};
use super::{Cracked, Mode, Piece, file_name, in_place};

/// 道の部分の番号。
const PATH: usize = 4;
/// 付け足しの部分の番号。
const EXTRA: usize = 5;

/// 書き方と、書いた中で起きたこと。
pub(super) struct Output<'a> {
    /// 呼び出しの URL_COMPONENTS。
    pub parts: &'a Parts,
    /// 受けた URL (W の関数は UTF-8 にしたもの)。
    pub text: &'a [u8],
    /// その場で戻した URL。
    pub work: &'a [u8],
    /// 分けた URL。
    pub cracked: &'a Cracked,
    /// フラグの意味。
    pub mode: Mode,
    /// 文字列の形。
    pub kind: Encoding,
    /// ポインタを返すときの URL の始まり。
    pub base: Va,
    /// 入らないバッファがあった。
    pub short: bool,
    /// UTF-8 でないバイトを一文字ずつにした。
    pub lossy: bool,
}

/// バイト列を UTF-16 にする。UTF-8 でなければ一バイトを一文字にし、`lossy` を立てる。
fn widened(bytes: &[u8], lossy: &mut bool) -> Vec<u16> {
    if let Ok(text) = core::str::from_utf8(bytes) {
        return text.encode_utf16().collect();
    }
    *lossy = true;
    bytes.iter().map(|&byte| u16::from(byte)).collect()
}

/// W の関数が中で A の関数に渡すバッファの、呼んだ側の文字の数に対する倍率。
const WIDE_ROOM: u64 = 4;

/// 部分を順に並べる。
const fn pieces(cracked: &Cracked) -> [Option<Piece>; 6] {
    [Some(cracked.scheme), cracked.host, cracked.user, cracked.pass, Some(cracked.path), cracked.extra]
}

impl Output<'_> {
    /// A の関数: 全ての部分を書き、番号とポートを書く。`file:` の道が名前にならなければ、そこで止めて偽。
    ///
    /// # Errors
    ///
    /// 書けない番地。
    pub(super) fn narrow(&mut self, guest: &mut Guest<'_>) -> Result<bool, Halt> {
        let layout = self.parts.layout;
        for ((index, piece), (slot, (offset, length_offset))) in pieces(self.cracked).into_iter().enumerate().zip(self.parts.slots.into_iter().zip(layout.pointers.into_iter().zip(layout.lengths))) {
            let length_at = field(self.parts.at, length_offset);
            match slot {
                Slot::Skip => {}
                Slot::Pointer => self.point(guest, (offset, length_offset), piece)?,
                Slot::Buffer(place, capacity) => {
                    let Some(bytes) = self.value(index, piece) else {
                        guest.write(length_at, &0_u32.to_le_bytes())?;
                        return Ok(false);
                    };
                    let count = sake_num::len32(bytes.len()).absent(Absent::OutOfRange, u32::MAX);
                    if count < capacity {
                        guest.write(place, &[bytes.as_slice(), &[0]].concat())?;
                        guest.write(length_at, &count.to_le_bytes())?;
                    } else {
                        self.short = true;
                        // ファイルの名前は、要る長さを返さない
                        if !(index == PATH && self.cracked.file.is_some()) {
                            guest.write(length_at, &count.saturating_add(1).to_le_bytes())?;
                        }
                    }
                }
            }
        }
        self.numbers(guest)?;
        Ok(true)
    }

    /// W の関数: A の関数に文字の数の 4 倍のバッファを渡すのと同じに、一つでも入らなければ何も書かない。入れば番号とポートを書き、
    /// 順に UTF-16 にして、入らない所で止める。
    ///
    /// # Errors
    ///
    /// 書けない番地。
    pub(super) fn wide(&mut self, guest: &mut Guest<'_>) -> Result<bool, Halt> {
        let mut values = Vec::new();
        for ((index, piece), slot) in pieces(self.cracked).into_iter().enumerate().zip(self.parts.slots) {
            let value = match slot {
                Slot::Buffer(_, capacity) => {
                    let Some(bytes) = self.value(index, piece) else { return Ok(false) };
                    let room = u64::from(capacity).saturating_mul(WIDE_ROOM);
                    if capacity > 0 && sake_num::len64(bytes.len()) > room {
                        self.short = true;
                        return Ok(true);
                    }
                    Some(bytes)
                }
                Slot::Skip | Slot::Pointer => None,
            };
            values.push((piece, slot, value));
        }
        self.numbers(guest)?;
        let layout = self.parts.layout;
        for ((piece, slot, value), (offset, length_offset)) in values.into_iter().zip(layout.pointers.into_iter().zip(layout.lengths)) {
            let length_at = field(self.parts.at, length_offset);
            match (slot, value) {
                (Slot::Pointer, _) => self.point(guest, (offset, length_offset), piece)?,
                (Slot::Buffer(place, capacity), Some(bytes)) => {
                    let mut units = widened(&bytes, &mut self.lossy);
                    let count = sake_num::len32(units.len()).absent(Absent::OutOfRange, u32::MAX);
                    if capacity == 0 {
                        guest.write(length_at, &count.to_le_bytes())?;
                        continue;
                    }
                    let fits = count < capacity;
                    if fits {
                        units.push(0);
                    } else {
                        units.truncate(sake_num::host_len(capacity));
                    }
                    let text: Vec<u8> = units.iter().flat_map(|unit| unit.to_le_bytes()).collect();
                    guest.write(place, &text)?;
                    if !fits {
                        self.short = true;
                        return Ok(true);
                    }
                    guest.write(length_at, &count.to_le_bytes())?;
                }
                _ => {}
            }
        }
        Ok(true)
    }

    /// 番号とポートを書く。
    fn numbers(&self, guest: &mut Guest<'_>) -> Result<(), Halt> {
        guest.write(field(self.parts.at, self.parts.layout.scheme_id), &self.cracked.scheme_id.to_le_bytes())?;
        guest.write(field(self.parts.at, self.parts.layout.port), &self.cracked.port.to_le_bytes())
    }

    /// ポインタと長さを書く。W は、受けた URL の戻す前の範囲を UTF-16 の位置にする。
    fn point(&self, guest: &mut Guest<'_>, (offset, length_offset): (u32, u32), piece: Option<Piece>) -> Result<(), Halt> {
        let (pointer, length) = match piece {
            Some(piece) => self.place(piece),
            None => (0, 0),
        };
        guest.write(field(self.parts.at, offset), &pointer_bytes(self.parts.width, pointer))?;
        guest.write(field(self.parts.at, length_offset), &length.to_le_bytes())
    }

    /// 部分のポインタと長さ。
    fn place(&self, piece: Piece) -> (u32, u32) {
        let (at, length) = if self.kind == Encoding::Wide {
            let mut lossy = false;
            let before = widened(self.text.get(..piece.at).absent(Absent::PastEnd, &[]), &mut lossy).len();
            let raw = self.text.get(piece.at..piece.at.saturating_add(piece.raw)).absent(Absent::PastEnd, &[]);
            (before.saturating_mul(2), widened(raw, &mut lossy).len())
        } else {
            (piece.at, piece.len)
        };
        let at = sake_num::len32(at).absent(Absent::OutOfRange, u32::MAX);
        (self.base.get().wrapping_add(at), sake_num::len32(length).absent(Absent::OutOfRange, u32::MAX))
    }

    /// バッファに書く中身 (終わりの 0 を除く。A はバイト、W は UTF-8)。`file:` の道が名前にならなければ `None`。
    fn value(&mut self, index: usize, piece: Option<Piece>) -> Option<Vec<u8>> {
        if index == PATH
            && let Some(source) = &self.cracked.file
        {
            return match self.kind {
                Encoding::Wide => file_name(&widened(source, &mut self.lossy)).map(|name| replaced(&name)),
                Encoding::Ansi => {
                    let units: Vec<u16> = source.iter().map(|&byte| u16::from(byte)).collect();
                    file_name(&units).map(|name| name.iter().filter_map(|&unit| u8::try_from(unit).ok()).collect())
                }
            };
        }
        let bytes = piece.and_then(|piece| self.work.get(piece.at..piece.at.saturating_add(piece.len))).absent(Absent::NotFound, &[]);
        let decode = self.mode == Mode::Decode && (index == PATH || index == EXTRA);
        Some(if decode { in_place(bytes) } else { bytes.to_vec() })
    }
}
