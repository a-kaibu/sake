//! キーボードのデータの形式 (dinput8.lib の `c_dfDIKeyboard`)。

/// 番地の欄を持つ構造体の大きさ。プログラムの幅で違う。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sizes {
    /// DIDATAFORMAT の大きさ。
    pub format: u32,
    /// DIOBJECTDATAFORMAT の大きさ。
    pub object: u32,
    /// DirectInput 8 の DIDEVICEOBJECTDATA の大きさ (uAppData が番地の幅)。
    pub record: u32,
    /// DIEFFESCAPE の大きさ (入力と出力の番地が番地の幅)。
    pub escape: u32,
}

impl Sizes {
    /// 32 ビットのプログラム。
    pub const NARROW: Self = Self { format: 24, object: 16, record: 20, escape: 24 };
    /// x64 のプログラム。
    pub const WIDE: Self = Self { format: 32, object: 24, record: 24, escape: 40 };
}
/// 状態の大きさ (キーごとに 1 バイト)。
pub const STATE_LEN: u32 = 256;
/// DIDF_RELAXIS (キーボードには軸が無い)。
const DIDF_RELAXIS: u32 = 2;
/// DIDFT_OPTIONAL | DIDFT_BUTTON。
const OPTIONAL_BUTTON: u32 = 0x8000_000C;

/// DIDATAFORMAT の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Header {
    /// `c_dfDIKeyboard` と同じ頭。オブジェクトの表の番地。
    Keyboard(u32),
    /// DIERR_INVALIDPARAM。
    Invalid,
    /// Windows で測っていない形式。
    Unmeasured,
}

/// DIDATAFORMAT の六つの語 (dwSize・dwObjSize・dwFlags・dwDataSize・dwNumObjs・rgodf) の形。
///
/// # 契約
/// - 拒む: `c_dfDIKeyboard` でない正しい形は `Unmeasured`
/// - 後: 構造体の大きさが幅のもの ([`Sizes`]) でないか、データの大きさが 4 の倍数でなければ `Invalid`。`c_dfDIKeyboard` の頭なら表の番地 @test(sake::guests dinput8::the_default_host_matches_windows) @kani(dinput_keyboard_format)
#[must_use]
pub const fn header(words: [u32; 6], sizes: Sizes) -> Header {
    let [size, object_size, flags, data_size, count, objects] = words;
    if size != sizes.format || !data_size.is_multiple_of(4) {
        return Header::Invalid;
    }
    if object_size == sizes.object && flags == DIDF_RELAXIS && data_size == STATE_LEN && count == STATE_LEN {
        Header::Keyboard(objects)
    } else {
        Header::Unmeasured
    }
}

/// `index` 番目の DIOBJECTDATAFORMAT の後ろの三つの語 (dwOfs・dwType・dwFlags) が `c_dfDIKeyboard` のものか。
///
/// # 契約
/// - 後: 番号 `index` のボタンを `index` バイト目に置く、無くてもよいオブジェクトなら真 @test(sake::guests dinput8::the_default_host_matches_windows) @kani(dinput_keyboard_format)
#[must_use]
pub fn is_key(index: u8, words: [u32; 3]) -> bool {
    let [offset, kind, flags] = words;
    let number = u32::from(index);
    offset == number && kind == OPTIONAL_BUTTON | (number << 8) && flags == 0
}
