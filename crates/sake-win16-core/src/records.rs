//! 関数ごとの構造体の、16 ビットと 32 ビットの形。欄の幅だけが違う構造体は [`sake_win16::layout`] が変える。

use sake_win16::far::low_word;
use sake_win16::layout::{clamped, signed};
use sake_win16::message::Thin;

/// 32 ビットの LOGFONT の長さ。GetObject の答えのうち最も長い。
pub const OBJECT: usize = 60;
/// 32 ビットの TEXTMETRIC の長さ。
pub const METRICS: usize = 56;
/// 32 ビットの MSG の長さ。
pub const MESSAGE: usize = 28;
/// 16 ビットの MSG の長さ。
pub const MESSAGE_THIN: usize = 18;
/// 16 ビットの WNDCLASS の長さ。
pub const CLASS_THIN: usize = 26;

/// 下の語。
const fn low(value: u32) -> [u8; 2] {
    let [a, b, _, _] = value.to_le_bytes();
    [a, b]
}

/// 4 バイトずつの値。
#[must_use]
pub fn words(bytes: &[u8]) -> Vec<u32> {
    bytes.as_chunks::<4>().0.iter().copied().map(u32::from_le_bytes).collect()
}

/// 4 バイトずつの値を並べたもの。
#[must_use]
pub fn bytes(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}

/// 引数の下の語の、符号の付いた 16 ビットの数を 32 ビットに広げる。
#[must_use]
pub fn int(value: u32) -> u32 {
    signed(u16::from_le_bytes(low(value)))
}

/// 値で積んだ POINT の、横と縦。
///
/// # 契約
/// - 後: 下の語が横、上の語が縦 @test(a_point_is_two_signed_words)
#[must_use]
pub fn point(value: u32) -> [u32; 2] {
    [int(value), int(value >> 16)]
}

/// 16 ビットの POINT が `count` 個並ぶバイト数。
///
/// # 契約
/// - 拒む: 符号の付いた数として負なら `None`
/// - 後: 一つが 4 バイト @test(points_widen_one_by_one)
#[must_use]
pub fn points_len(count: u32) -> Option<usize> {
    usize::try_from(count.cast_signed()).ok().map(|count| count.saturating_mul(4))
}

/// 16 ビットの手続きが WM_GETTEXT に答えた値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Filled {
    /// 手続きの答え (下の語が、終わりの 0 を除く文字数)。
    pub value: u32,
    /// 32 ビットの側の場所の大きさ。
    pub room: u32,
}

impl Filled {
    /// 写すバイト数。
    ///
    /// # 契約
    /// - 後: 終わりの 0 を含み、場所の大きさを越えない @test(filled_text_stays_in_its_room)
    #[must_use]
    pub fn copied(self) -> u32 {
        low_word(self.value).saturating_add(1).min(self.room)
    }
}

/// 時刻。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clock {
    /// 時。
    pub hour: u16,
    /// 分。
    pub minute: u16,
    /// 秒。
    pub second: u16,
    /// ミリ秒。
    pub millisecond: u16,
}

impl Clock {
    /// DOS の時刻の CX と DX: CH に時、CL に分、DH に秒、DL に 100 分の 1 秒。
    ///
    /// # 契約
    /// - 後: 100 分の 1 秒は端数を捨てる @test(a_clock_packs_into_two_words)
    #[must_use]
    pub fn dos(self) -> (u16, u16) {
        let byte = |word: u16| word.to_le_bytes()[0];
        (u16::from_le_bytes([byte(self.minute), byte(self.hour)]), u16::from_le_bytes([byte(self.millisecond / 10), byte(self.second)]))
    }
}

/// 16 ビットの POINT の並び `thin` の、32 ビットの形。
#[must_use]
pub fn points(thin: &[u8]) -> Vec<u8> {
    thin.as_chunks::<2>().0.iter().flat_map(|pair| signed(u16::from_le_bytes(*pair)).to_le_bytes()).collect()
}

/// GetObject が書いた長さ `len` の構造体の、16 ビットの形。
///
/// # 契約
/// - 拒む: BITMAP・LOGBRUSH・LOGPEN・LOGFONT のどの長さでもなければ `None`
/// - 後: 数は下の語、バイトと色はそのまま @test(drawing_objects_shrink_to_their_low_words)
#[must_use]
pub fn object(len: u32, bytes: &[u8; OBJECT]) -> Option<Vec<u8>> {
    let wide = words(bytes);
    match (len, &wide[..]) {
        // BITMAP: 種類、幅、高さ、一行のバイト数、面の数、画素のビット数、番地。
        (24, [kind, width, height, stride, depth, ..]) => {
            let [planes, _, bits, _] = depth.to_le_bytes();
            Some([low(*kind), low(*width), low(*height), low(*stride), [planes, bits], [0, 0], [0, 0]].concat())
        }
        // LOGBRUSH: 形、色、網。
        (12, [style, color, hatch, ..]) => Some([&low(*style)[..], &color.to_le_bytes(), &low(*hatch)].concat()),
        // LOGPEN: 形、太さ、色。
        (16, [style, x, y, color, ..]) => Some([&low(*style)[..], &low(*x), &low(*y), &color.to_le_bytes()].concat()),
        // LOGFONT: 五つの数、八つのバイト、書体の名前。
        (60, [height, width, escapement, orientation, weight, ..]) => {
            let numbers = [low(*height), low(*width), low(*escapement), low(*orientation), low(*weight)].concat();
            Some([&numbers[..], bytes.get(20..)?].concat())
        }
        _ => None,
    }
}

/// 32 ビットの TEXTMETRIC `bytes` の、16 ビットの形。
///
/// # 契約
/// - 後: 八つの寸法、九つのバイト、三つの寸法の順 @test(text_metrics_reorder_their_fields)
#[must_use]
pub fn metrics(bytes: &[u8; METRICS]) -> Vec<u8> {
    let wide = words(bytes);
    let mut out: Vec<u8> = wide.iter().take(8).flat_map(|value| low(*value)).collect();
    let [.., first, last, default, wrap, italic, underlined, struck, pitch, set, _, _, _] = *bytes;
    out.extend([italic, underlined, struck, first, last, default, wrap, pitch, set]);
    out.extend(wide.iter().skip(8).take(3).flat_map(|value| low(*value)));
    out
}

/// 32 ビットの SIZE の幅と高さを DX:AX に詰める。
///
/// # 契約
/// - 後: 高さの下の語が上、幅の下の語が下 @test(an_extent_packs_into_a_long)
#[must_use]
pub const fn extent(size: &[u8; 8]) -> u32 {
    let [a, b, _, _, c, d, _, _] = *size;
    u32::from_le_bytes([a, b, c, d])
}

/// 16 ビットの WNDCLASS の欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowClass {
    /// 形。
    pub style: u32,
    /// 手続きの far の番地。
    pub procedure: u32,
    /// クラスの余分のバイト数。
    pub class_extra: u32,
    /// ウィンドウの余分のバイト数。
    pub window_extra: u32,
    /// モジュールの実体。
    pub instance: u32,
    /// アイコン。
    pub icon: u32,
    /// カーソル。
    pub cursor: u32,
    /// 背景のブラシか、システムの色の番号に 1 を足した値。
    pub background: u32,
    /// メニューの名前。
    pub menu: u32,
    /// クラスの名前。
    pub name: u32,
}

impl WindowClass {
    /// `bytes` の欄。
    ///
    /// # 契約
    /// - 後: 語は 0 で広げた値、番地は far のまま @test(a_window_class_reads_every_field)
    #[must_use]
    pub fn read(bytes: &[u8; CLASS_THIN]) -> WindowClass {
        let [s0, s1, p0, p1, p2, p3, c0, c1, w0, w1, i0, i1, o0, o1, u0, u1, b0, b1, m0, m1, m2, m3, n0, n1, n2, n3] = *bytes;
        let word = |[low, high]: [u8; 2]| u32::from_le_bytes([low, high, 0, 0]);
        WindowClass {
            style: word([s0, s1]),
            procedure: u32::from_le_bytes([p0, p1, p2, p3]),
            class_extra: word([c0, c1]),
            window_extra: word([w0, w1]),
            instance: word([i0, i1]),
            icon: word([o0, o1]),
            cursor: word([u0, u1]),
            background: word([b0, b1]),
            menu: u32::from_le_bytes([m0, m1, m2, m3]),
            name: u32::from_le_bytes([n0, n1, n2, n3]),
        }
    }
}

/// 取り出したメッセージの、引数の外の欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Posted {
    /// ウィンドウの 16 ビットの番号。
    pub hwnd: u16,
    /// 送られた時刻。
    pub time: u32,
    /// カーソルの横と縦 (32 ビット)。
    pub place: [u32; 2],
}

/// 16 ビットの MSG を書く。位置は 16 ビットに収まる端に寄せる。
///
/// # 契約
/// - 後: [`thin_message`] が読み戻す @test(a_message_survives_the_trip)
#[must_use]
pub fn message(posted: Posted, thin: Thin) -> Vec<u8> {
    let [x, y] = posted.place.map(|value| clamped(value).to_le_bytes());
    [&posted.hwnd.to_le_bytes()[..], &thin.message.to_le_bytes(), &thin.word.to_le_bytes(), &thin.long.to_le_bytes(), &posted.time.to_le_bytes(), &x, &y].concat()
}

/// 16 ビットの MSG を読む。
///
/// # 契約
/// - 後: 位置は符号の付いた数として広げる @test(a_message_survives_the_trip)
#[must_use]
pub fn thin_message(bytes: &[u8; MESSAGE_THIN]) -> (Posted, Thin) {
    let [h0, h1, m0, m1, w0, w1, l0, l1, l2, l3, t0, t1, t2, t3, x0, x1, y0, y1] = *bytes;
    let word = |a, b| u16::from_le_bytes([a, b]);
    let thin = Thin { message: word(m0, m1), word: word(w0, w1), long: u32::from_le_bytes([l0, l1, l2, l3]) };
    (Posted { hwnd: word(h0, h1), time: u32::from_le_bytes([t0, t1, t2, t3]), place: [signed(word(x0, x1)), signed(word(y0, y1))] }, thin)
}

#[cfg(test)]
mod tests;
