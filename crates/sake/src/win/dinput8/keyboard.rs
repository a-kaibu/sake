//! キーボードのデータの形式 (dinput8.lib の `c_dfDIKeyboard`)。

/// DIDATAFORMAT の大きさ。
pub(super) const FORMAT_SIZE: u32 = 24;
/// DIOBJECTDATAFORMAT の大きさ。
pub(super) const OBJECT_SIZE: u32 = 16;
/// 状態の大きさ (キーごとに 1 バイト)。
pub(super) const STATE_LEN: u32 = 256;
/// DIDF_RELAXIS (キーボードには軸が無い)。
const DIDF_RELAXIS: u32 = 2;
/// DIDFT_OPTIONAL | DIDFT_BUTTON。
const OPTIONAL_BUTTON: u32 = 0x8000_000C;

/// DIDATAFORMAT の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Header {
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
/// - 後: 構造体の大きさが 24 でないか、データの大きさが 4 の倍数でなければ `Invalid`。`c_dfDIKeyboard` の頭なら表の番地 @test(sake::guests dinput8::the_default_host_matches_windows) @kani(dinput_keyboard_format)
///
/// 篩型で絞らない: 語はどの値でも (比べるだけ)
#[flux_rs::spec(fn([u32; 6]) -> Header)]
pub(super) const fn header(words: [u32; 6]) -> Header {
    let [size, object_size, flags, data_size, count, objects] = words;
    if size != FORMAT_SIZE || !data_size.is_multiple_of(4) {
        return Header::Invalid;
    }
    if object_size == OBJECT_SIZE && flags == DIDF_RELAXIS && data_size == STATE_LEN && count == STATE_LEN {
        Header::Keyboard(objects)
    } else {
        Header::Unmeasured
    }
}

/// `index` 番目の DIOBJECTDATAFORMAT の後ろの三つの語 (dwOfs・dwType・dwFlags) が `c_dfDIKeyboard` のものか。
///
/// # 契約
/// - 後: 番号 `index` のボタンを `index` バイト目に置く、無くてもよいオブジェクトなら真 @test(sake::guests dinput8::the_default_host_matches_windows) @kani(dinput_keyboard_format)
///
/// 篩型で絞らない: 語はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u8, [u32; 3]) -> bool)]
pub(super) fn is_key(index: u8, words: [u32; 3]) -> bool {
    let [offset, kind, flags] = words;
    let number = u32::from(index);
    offset == number && kind == OPTIONAL_BUTTON | (number << 8) && flags == 0
}
