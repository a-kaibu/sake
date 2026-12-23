//! 引数の拒み方の規則。全て Windows 実機 (guest/wicbitmap.golden・guest/wicedge.golden・guest/wicconvert.golden) で測った。

use sake_image::{Rect, Size, Turn};

#[cfg(kani)]
mod proofs;

/// メソッドの失敗の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Refusal {
    /// E_INVALIDARG。
    InvalidArgument,
    /// E_NOINTERFACE。
    NoInterface,
    /// E_OUTOFMEMORY。
    OutOfMemory,
    /// WINCODEC_ERR_VALUEOVERFLOW。
    ValueOverflow,
    /// WINCODEC_ERR_WRONGSTATE。
    WrongState,
    /// WINCODEC_ERR_NOTINITIALIZED。
    NotInitialized,
    /// WINCODEC_ERR_ALREADYLOCKED。
    AlreadyLocked,
    /// WINCODEC_ERR_PALETTEUNAVAILABLE。
    PaletteUnavailable,
    /// WINCODEC_ERR_COMPONENTNOTFOUND。
    ComponentNotFound,
    /// WINCODEC_ERR_INSUFFICIENTBUFFER。
    InsufficientBuffer,
    /// WINCODEC_ERR_VALUEOUTOFRANGE。
    ValueOutOfRange,
    /// WINCODEC_ERR_UNKNOWNIMAGEFORMAT。
    UnknownImage,
    /// WINCODEC_ERR_BADHEADER。
    BadHeader,
    /// WINCODEC_ERR_STREAMREAD。
    StreamRead,
    /// WINCODEC_ERR_BADIMAGE。
    BadImage,
    /// WINCODEC_ERR_FRAMEMISSING。
    FrameMissing,
    /// WINCODEC_ERR_UNSUPPORTEDOPERATION。
    UnsupportedOperation,
    /// WINCODEC_ERR_CODECNOTHUMBNAIL。
    NoThumbnail,
    /// E_NOTIMPL。
    NotImplemented,
    /// ERROR_ACCESS_DENIED の HRESULT。
    AccessDenied,
    /// ERROR_INVALID_HANDLE の HRESULT。
    InvalidHandle,
    /// ERROR_NEGATIVE_SEEK の HRESULT。
    NegativeSeek,
    /// STG_E_SEEKERROR。
    SeekError,
    /// STG_E_MEDIUMFULL。
    MediumFull,
    /// WINCODEC_ERR_PROPERTYNOTFOUND。
    PropertyNotFound,
    /// WINCODEC_ERR_PROPERTYNOTSUPPORTED。
    PropertyNotSupported,
    /// WINCODEC_ERR_INVALIDQUERYREQUEST。
    InvalidQuery,
    /// WINCODEC_ERR_UNEXPECTEDMETADATATYPE。
    UnexpectedMetadata,
    /// WINCODEC_ERR_REQUESTONLYVALIDATMETADATAROOT。
    RootOnly,
    /// WINCODEC_ERR_INVALIDQUERYCHARACTER。
    InvalidQueryCharacter,
    /// WINCODEC_ERR_UNSUPPORTEDVERSION。
    UnsupportedVersion,
    /// ERROR_INSUFFICIENT_BUFFER の HRESULT。
    ShortBuffer,
    /// DISP_E_TYPEMISMATCH。
    TypeMismatch,
    /// DISP_E_OVERFLOW。
    TypeOverflow,
}

/// Windows のエラー `error` の HRESULT (HRESULT_FROM_WIN32 の、0 でない 16 ビットのエラー)。
///
/// # 契約
/// - 後: 上の 16 ビットが 0x8007、下の 16 ビットがエラーの下の 16 ビット @kani(wic_refusals_are_failures) @test(sake::guests wicstream::the_default_host_matches_windows)
///
/// 篩型で絞らない: エラーはどの値でも (下の 16 ビットを取るだけ)
#[flux_rs::spec(fn(u32) -> u32)]
pub(super) const fn of_windows(error: u32) -> u32 {
    let [a, b, ..] = error.to_le_bytes();
    u32::from_le_bytes([a, b, 7, 0x80])
}

impl Refusal {
    /// 答えの HRESULT。
    ///
    /// # 契約
    /// - 後: 失敗の HRESULT (最上位のビットが立つ) @kani(wic_refusals_are_failures) @test(sake::guests wicedge::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 列挙の値だけ
    #[flux_rs::spec(fn(Self) -> u32)]
    pub(super) const fn code(self) -> u32 {
        match self {
            Refusal::InvalidArgument => 0x8007_0057,
            Refusal::NoInterface => 0x8000_4002,
            Refusal::OutOfMemory => 0x8007_000E,
            Refusal::ValueOverflow => 0x8007_0216,
            Refusal::WrongState => 0x8898_2F04,
            Refusal::NotInitialized => 0x8898_2F0C,
            Refusal::AlreadyLocked => 0x8898_2F0D,
            Refusal::PaletteUnavailable => 0x8898_2F45,
            Refusal::ComponentNotFound => 0x8898_2F50,
            Refusal::InsufficientBuffer => 0x8898_2F8C,
            Refusal::ValueOutOfRange => 0x8898_2F05,
            Refusal::UnknownImage => 0x8898_2F07,
            Refusal::BadHeader => 0x8898_2F61,
            Refusal::StreamRead => 0x8898_2F72,
            Refusal::BadImage => 0x8898_2F60,
            Refusal::FrameMissing => 0x8898_2F62,
            Refusal::UnsupportedOperation => 0x8898_2F81,
            Refusal::NoThumbnail => 0x8898_2F44,
            Refusal::NotImplemented => 0x8000_4001,
            Refusal::AccessDenied => of_windows(5),
            Refusal::InvalidHandle => of_windows(6),
            Refusal::NegativeSeek => of_windows(131),
            Refusal::SeekError => 0x8003_0019,
            Refusal::MediumFull => 0x8003_0070,
            Refusal::PropertyNotFound => 0x8898_2F40,
            Refusal::PropertyNotSupported => 0x8898_2F41,
            Refusal::InvalidQuery => 0x8898_2F90,
            Refusal::UnexpectedMetadata => 0x8898_2F91,
            Refusal::RootOnly => 0x8898_2F92,
            Refusal::InvalidQueryCharacter => 0x8898_2F93,
            Refusal::UnsupportedVersion => 0x8898_2F0B,
            Refusal::ShortBuffer => of_windows(122),
            Refusal::TypeMismatch => 0x8002_0005,
            Refusal::TypeOverflow => 0x8002_000A,
        }
    }
}

/// 絵の源の種類。上に作った物が源に足す参照の数は、これで決まる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    /// ビットマップ (写さないものと、遅れて写すものも)。
    Bitmap,
    /// 切り抜き。
    Clipper,
    /// 変換器・向きの変換・大きさの変換。
    Filter,
}

impl Kind {
    /// 変換器が源に足す参照の数。`converts` は形式を変えるか。
    ///
    /// # 契約
    /// - 後: ビットマップの形式を変えるときだけ四つ、ほかは三つ @kani(wic_references_are_counted) @test(sake::guests wicscaler::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 列挙の値だけ
    #[flux_rs::spec(fn(Self, bool) -> usize)]
    pub(super) const fn converter_holds(self, converts: bool) -> usize {
        if converts && matches!(self, Kind::Bitmap) { 4 } else { 3 }
    }

    /// 向きの変換が源に足す参照の数。`swaps` は縦と横を入れ替えるか。
    ///
    /// # 契約
    /// - 後: ビットマップは一つ (入れ替えるなら二つ)、切り抜きは一つ、ほかは二つ @kani(wic_references_are_counted) @test(sake::guests wicscaler::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 列挙の値だけ
    #[flux_rs::spec(fn(Self, bool) -> usize)]
    pub(super) const fn turner_holds(self, swaps: bool) -> usize {
        match self {
            Kind::Bitmap if swaps => 2,
            Kind::Bitmap | Kind::Clipper => 1,
            Kind::Filter => 2,
        }
    }

    /// 大きさの変換が源に足す参照の数。`converts` は答える形式が源の形式と違うか。
    ///
    /// # 契約
    /// - 後: 形式がそのままならビットマップと切り抜きは二つでほかは三つ。変えるなら切り抜きは三つでほかは四つ @kani(wic_references_are_counted) @test(sake::guests wicscaler::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 列挙の値だけ
    #[flux_rs::spec(fn(Self, bool) -> usize)]
    pub(super) const fn scaler_holds(self, converts: bool) -> usize {
        match (self, converts) {
            (Kind::Bitmap | Kind::Clipper, false) => 2,
            (Kind::Clipper, true) | (Kind::Filter, false) => 3,
            (Kind::Bitmap | Kind::Filter, true) => 4,
        }
    }
}

/// 大きさの変換の、源の形式 (1 画素 `bits` ビット) で数えた絵の大きさが 32 ビットの計算に収まるか。
///
/// # 契約
/// - 拒む: 一行のビット数に 7 を足して 0x7fffffff を超えるか、4 の倍数の行の幅と高さの積が 0xffffffff を超えれば `ValueOverflow` @kani(wic_scaled_sizes)
/// - 後: 積は 32 ビットに収まる @kani(wic_scaled_sizes) @test(sake::guests wicscaler::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (拒む)
#[flux_rs::spec(fn(u8, Size) -> Result<(), Refusal>)]
pub(super) fn scaled(bits: u8, size: Size) -> Result<(), Refusal> {
    let row = u64::from(size.width).wrapping_mul(u64::from(bits)).wrapping_add(7);
    if row > 0x7FFF_FFFF {
        return Err(Refusal::ValueOverflow);
    }
    let stride = aligned(row.wrapping_shr(3))?;
    if u64::from(stride).wrapping_mul(u64::from(size.height)) > 0xFFFF_FFFF { Err(Refusal::ValueOverflow) } else { Ok(()) }
}

/// ゲストの WICRect の四つの語 (X・Y・Width・Height)。
pub(super) type Words = [i32; 4];

/// 絵の中の矩形。負の値はどれも桁あふれとして断る (ビットマップ)。
///
/// # 契約
/// - 拒む: 負の値があれば `ValueOverflow`、空か絵からはみ出せば `InvalidArgument` @kani(wic_rectangles_are_checked)
/// - 後: 絵に収まる空でない矩形 @kani(wic_rectangles_are_checked)
///
/// 篩型で絞らない: 語はどの値でも (拒む)
#[flux_rs::spec(fn([i32; 4], Size) -> Result<Rect, Refusal>)]
pub(super) fn inside(words: Words, size: Size) -> Result<Rect, Refusal> {
    let [x, y, width, height] = words;
    let (Ok(x), Ok(y), Ok(width), Ok(height)) = (u32::try_from(x), u32::try_from(y), u32::try_from(width), u32::try_from(height)) else {
        return Err(Refusal::ValueOverflow);
    };
    let rect = Rect { x, y, size: Size { width, height } };
    if width == 0 || height == 0 || !size.holds(rect) { Err(Refusal::InvalidArgument) } else { Ok(rect) }
}

/// 絵の中の矩形。負の値も E_INVALIDARG で断る (切り抜き)。
///
/// # 契約
/// - 拒む: 負の値があるか、空か、絵からはみ出せば `InvalidArgument` @kani(wic_rectangles_are_checked)
/// - 後: 絵に収まる空でない矩形 @kani(wic_rectangles_are_checked)
///
/// 篩型で絞らない: 語はどの値でも (拒む)
#[flux_rs::spec(fn([i32; 4], Size) -> Result<Rect, Refusal>)]
pub(super) fn clipped(words: Words, size: Size) -> Result<Rect, Refusal> {
    inside(words, size).map_err(|_| Refusal::InvalidArgument)
}

/// 負の幅と高さだけを断る (変換器と向きの変換は、源を読む前にこれと大きさを見る)。
///
/// # 契約
/// - 拒む: 負の幅か高さは `InvalidArgument` @kani(wic_rectangles_are_checked)
/// - 後: 幅と高さ @kani(wic_rectangles_are_checked)
///
/// 篩型で絞らない: 語はどの値でも (拒む)
#[flux_rs::spec(fn([i32; 4]) -> Result<Size, Refusal>)]
pub(super) fn extent(words: Words) -> Result<Size, Refusal> {
    let [_, _, width, height] = words;
    match (u32::try_from(width), u32::try_from(height)) {
        (Ok(width), Ok(height)) => Ok(Size { width, height }),
        (Err(_), _) | (_, Err(_)) => Err(Refusal::InvalidArgument),
    }
}

/// 行の幅が一行のバイト数に足りるか。
///
/// # 契約
/// - 拒む: 足りなければ `InvalidArgument`
/// - 後: 隣の行と重ならない @kani(wic_buffers_hold_the_rows)
///
/// 篩型で絞らない: 大きさはどの値でも (拒む)
#[flux_rs::spec(fn(u64, u32) -> Result<(), Refusal>)]
pub(super) const fn wide_enough(row: u64, stride: u32) -> Result<(), Refusal> {
    let [a, b, c, d] = stride.to_le_bytes();
    if u64::from_le_bytes([a, b, c, d, 0, 0, 0, 0]) < row { Err(Refusal::InvalidArgument) } else { Ok(()) }
}

/// `height` 行を `stride` おきに置いたときのバイト数 (最後の行は一行のバイト数だけ)。
///
/// # 契約
/// - 後: 行が無ければ 0 @kani(wic_buffers_hold_the_rows)
///
/// 篩型で絞らない: 大きさはどの値でも
#[flux_rs::spec(fn(u64, u32, u32) -> u64)]
pub(super) fn span(row: u64, stride: u32, height: u32) -> u64 {
    match height.checked_sub(1) {
        None => 0,
        Some(before) => u64::from(stride).wrapping_mul(u64::from(before)).saturating_add(row),
    }
}

/// `size` バイトの置き場に、`stride` おきの `height` 行が入るか。
///
/// # 契約
/// - 拒む: 入らなければ `InsufficientBuffer`
/// - 後: 全ての行の終わりが `size` までにある @kani(wic_buffers_hold_the_rows)
///
/// 篩型で絞らない: 大きさはどの値でも (拒む)
#[flux_rs::spec(fn(u64, u32, u32, u32) -> Result<(), Refusal>)]
pub(super) fn long_enough(row: u64, stride: u32, height: u32, size: u32) -> Result<(), Refusal> {
    if u64::from(size) < span(row, stride, height) { Err(Refusal::InsufficientBuffer) } else { Ok(()) }
}

/// CreateBitmap の option (WICBitmapCreateCacheOption)。上の 4 ビットは見ない。
///
/// # 契約
/// - 拒む: 0 (WICBitmapNoCache) は `InvalidArgument`、3 以上は `OutOfMemory` @kani(wic_cache_options)
/// - 後: 1 (使うときに置く) は偽、2 (今置く) は真 @kani(wic_cache_options)
///
/// 篩型で絞らない: 語はどの値でも (拒む)
#[flux_rs::spec(fn(u32) -> Result<bool, Refusal>)]
pub(super) const fn cached(option: u32) -> Result<bool, Refusal> {
    match option & 0x0FFF_FFFF {
        0 => Err(Refusal::InvalidArgument),
        1 => Ok(false),
        2 => Ok(true),
        _ => Err(Refusal::OutOfMemory),
    }
}

/// CreateBitmapFromSourceRect の一つの向きの範囲: 源の長さ `length` に切り詰めた始まりと長さ。
///
/// # 契約
/// - 拒む: 空の範囲・源の外から始まる範囲・0x80000000 以上の長さは `InvalidArgument`、終わりが 0x7fffffff を超えれば `ValueOverflow` @kani(wic_ranges_are_cut)
/// - 後: 源に収まる空でない範囲 @kani(wic_ranges_are_cut)
///
/// 篩型で絞らない: 語はどの値でも (拒む)
#[flux_rs::spec(fn(u32, u32, u32) -> Result<(u32, u32), Refusal>)]
pub(super) const fn cut(start: u32, count: u32, length: u32) -> Result<(u32, u32), Refusal> {
    if count == 0 || count > 0x7FFF_FFFF || start >= length {
        return Err(Refusal::InvalidArgument);
    }
    match start.checked_add(count) {
        Some(end) if end <= 0x7FFF_FFFF => Ok((start, if end > length { length.wrapping_sub(start) } else { count })),
        Some(_) | None => Err(Refusal::ValueOverflow),
    }
}

/// Lock の旗 (WICBitmapLockFlags)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Access {
    /// WICBitmapLockRead。
    pub read: bool,
    /// WICBitmapLockWrite。
    pub write: bool,
}

impl Access {
    /// 旗の語。
    ///
    /// # 契約
    /// - 拒む: 読みも書きも立っていなければ `InvalidArgument` (他のビットは見ない)
    /// - 後: 読むか書くかの少なくとも一方 @kani(wic_locks_exclude_writers)
    ///
    /// 篩型で絞らない: 語はどの値でも (拒む)
    #[flux_rs::spec(fn(u32) -> Result<Self, Refusal>)]
    pub(super) const fn of(flags: u32) -> Result<Access, Refusal> {
        let access = Access { read: flags & 1 != 0, write: flags & 2 != 0 };
        if access.read || access.write { Ok(access) } else { Err(Refusal::InvalidArgument) }
    }
}

/// 一つのビットマップの、今の据え付け。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Locks {
    /// 無い。
    #[default]
    Free,
    /// 読むだけの据え付けの数。
    Shared(core::num::NonZeroU32),
    /// 書く据え付けが一つ。
    Exclusive,
}

impl Locks {
    /// 据え付けを一つ足す。
    ///
    /// # 契約
    /// - 拒む: 読むだけどうしの他は `AlreadyLocked` @kani(wic_locks_exclude_writers)
    /// - 後: 足した後の据え付け @kani(wic_locks_exclude_writers)
    ///
    /// 篩型で絞らない: 列挙の値だけ
    #[flux_rs::spec(fn(Self, Access) -> Result<Self, Refusal>)]
    pub(super) const fn locked(self, access: Access) -> Result<Locks, Refusal> {
        match (self, access.write) {
            (Locks::Free, true) => Ok(Locks::Exclusive),
            (Locks::Free, false) => Ok(Locks::Shared(core::num::NonZeroU32::MIN)),
            (Locks::Shared(count), false) => match count.checked_add(1) {
                Some(count) => Ok(Locks::Shared(count)),
                None => Err(Refusal::AlreadyLocked),
            },
            (Locks::Shared(_), true) | (Locks::Exclusive, _) => Err(Refusal::AlreadyLocked),
        }
    }

    /// 据え付けを一つ外す。
    ///
    /// # 契約
    /// - 後: 足す前の据え付け @kani(wic_locks_exclude_writers)
    ///
    /// 篩型で絞らない: 列挙の値だけ
    #[flux_rs::spec(fn(Self) -> Self)]
    pub(super) const fn unlocked(self) -> Locks {
        match self {
            Locks::Free | Locks::Exclusive => Locks::Free,
            Locks::Shared(count) => match core::num::NonZeroU32::new(count.get().wrapping_sub(1)) {
                Some(left) => Locks::Shared(left),
                None => Locks::Free,
            },
        }
    }
}

/// 4 の倍数へ切り上げた行の幅。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ `ValueOverflow` @kani(wic_buffers_hold_the_rows)
/// - 後: `row` 以上の最小の 4 の倍数 @kani(wic_buffers_hold_the_rows)
///
/// 篩型で絞らない: 大きさはどの値でも (拒む)
#[flux_rs::spec(fn(u64) -> Result<u32, Refusal>)]
pub(super) fn aligned(row: u64) -> Result<u32, Refusal> {
    row.checked_next_multiple_of(4).and_then(|stride| u32::try_from(stride).ok()).ok_or(Refusal::ValueOverflow)
}

/// 向きを変えた絵の矩形の語を、大きさ `under` の元の絵の矩形の語にする。はみ出した矩形も、元の絵のはみ出した矩形になる。
///
/// # 契約
/// - 前: 幅と高さは負でない
/// - 後: 収まる矩形なら [`Turn::source`] の矩形。32 ビットに収まらない値は端に切り詰める @kani(wic_turned_words)
///
/// 篩型で絞らない: 語はどの値でも
#[flux_rs::spec(fn([i32; 4], sake_image::Turn, Size) -> [i32; 4])]
pub(super) fn turned(words: Words, turn: Turn, under: Size) -> Words {
    let [x, y, width, height] = words;
    let (x, y, width, height) = if turn.swaps() { (y, x, height, width) } else { (x, y, width, height) };
    let flipped = |flip: bool, length: u32, start: i32, count: i32| {
        if !flip {
            return start;
        }
        let at = i64::from(length).wrapping_sub(i64::from(start)).wrapping_sub(i64::from(count));
        let [a, b, c, d, ..] = at.clamp(i64::from(i32::MIN), i64::from(i32::MAX)).to_le_bytes();
        i32::from_le_bytes([a, b, c, d])
    };
    [flipped(turn.across(), under.width, x, width), flipped(turn.down(), under.height, y, height), width, height]
}
