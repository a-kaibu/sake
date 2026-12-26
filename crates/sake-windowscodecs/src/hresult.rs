//! 失敗の答えの HRESULT。全て Windows 実機 (guest/wicbitmap.golden・guest/wicedge.golden・guest/wicconvert.golden) で測った。

use sake_windowscodecs_core::refusal::Refusal;

#[cfg(kani)]
mod proofs;

/// Windows のエラー `error` の HRESULT (HRESULT_FROM_WIN32 の、0 でない 16 ビットのエラー)。
///
/// # 契約
/// - 後: 上の 16 ビットが 0x8007、下の 16 ビットがエラーの下の 16 ビット @kani(wic_refusals_are_failures) @test(sake::guests wicstream::the_default_host_matches_windows)
///
/// 篩型で絞らない: エラーはどの値でも (下の 16 ビットを取るだけ)
pub(super) const fn of_windows(error: u32) -> u32 {
    let [a, b, ..] = error.to_le_bytes();
    u32::from_le_bytes([a, b, 7, 0x80])
}

/// 答えの HRESULT。
///
/// # 契約
/// - 後: 失敗の HRESULT (最上位のビットが立つ) @kani(wic_refusals_are_failures) @test(sake::guests wicedge::the_default_host_matches_windows)
///
/// 篩型で絞らない: 列挙の値だけ
pub(super) const fn code(refusal: Refusal) -> u32 {
    match refusal {
        Refusal::InvalidArgument => 0x8007_0057,
        Refusal::NoInterface => 0x8000_4002,
        Refusal::OutOfMemory => 0x8007_000E,
        Refusal::ValueOverflow => 0x8007_0216,
        Refusal::WrongState => 0x8898_2F04,
        Refusal::NotInitialized => 0x8898_2F0C,
        Refusal::AlreadyLocked => 0x8898_2F0D,
        Refusal::PaletteUnavailable => 0x8898_2F45,
        Refusal::UnsupportedPixelFormat => 0x8898_2F80,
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
