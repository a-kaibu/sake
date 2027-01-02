//! 失敗の答えとその HRESULT。全て Windows 実機 (guest/wicbitmap.golden・guest/wicedge.golden・guest/wicconvert.golden) で測った。

use sake_image::Fault;

#[cfg(kani)]
mod proofs;

/// メソッドの失敗の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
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
    /// WINCODEC_ERR_UNSUPPORTEDPIXELFORMAT。
    UnsupportedPixelFormat,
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
    /// WINCODEC_ERR_BADMETADATAHEADER。
    BadMetadataHeader,
    /// WINCODEC_ERR_UNEXPECTEDSIZE。x:xmpmeta の中の形の違う XMP と、行の足りない絵の Commit が答える。
    UnexpectedSize,
    /// WINCODEC_ERR_CODECTOOMANYSCANLINES。
    TooManyLines,
    /// WINCODEC_ERR_SOURCERECTDOESNOTMATCHDIMENSIONS。
    SourceRectMismatch,
    /// E_FAIL。
    Failed,
    /// WINCODEC_ERR_BADIMAGE。
    BadImage,
    /// WINCODEC_ERR_STREAMWRITE。PNG の書き手が流れへ書けないときの答え。
    StreamWrite,
    /// WINCODEC_ERR_PROPERTYUNEXPECTEDTYPE。絵の設定に、違う種類の VARIANT を書いた。
    PropertyType,
    /// WINCODEC_ERR_INTERNALERROR。JPEG の区切りを失ったエンコーダーの Commit の答え。
    Internal,
    /// WINCODEC_ERR_IMAGESIZEOUTOFRANGE。
    ImageSizeOutOfRange,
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
#[must_use]
pub const fn of_windows(error: u32) -> u32 {
    let [a, b, ..] = error.to_le_bytes();
    u32::from_le_bytes([a, b, 7, 0x80])
}

/// 答えの HRESULT。
///
/// # 契約
/// - 後: 失敗の HRESULT (最上位のビットが立つ) @kani(wic_refusals_are_failures) @test(sake::guests wicedge::the_default_host_matches_windows)
#[must_use]
pub const fn code(refusal: Refusal) -> u32 {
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
        Refusal::UnknownImage => 0x8898_2F07,
        Refusal::BadHeader => 0x8898_2F61,
        Refusal::StreamRead => 0x8898_2F72,
        Refusal::BadMetadataHeader => 0x8898_2F63,
        Refusal::UnexpectedSize => 0x8898_2F8F,
        Refusal::TooManyLines => 0x8898_2F46,
        Refusal::SourceRectMismatch => 0x8898_2F49,
        Refusal::Failed => 0x8000_4005,
        Refusal::BadImage => 0x8898_2F60,
        Refusal::FrameMissing => 0x8898_2F62,
        Refusal::StreamWrite => 0x8898_2F71,
        Refusal::Internal => 0x8898_2F48,
        Refusal::ValueOutOfRange => 0x8898_2F05,
        Refusal::PropertyType => 0x8898_2F8E,
        Refusal::ImageSizeOutOfRange => 0x8898_2F51,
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

/// 読めないファイルの答え。
///
/// # 契約
/// - 後: Windows の答え @test(sake::guests wicpng::the_default_host_matches_windows) @kani(wic_faults_are_failures)
#[must_use]
pub const fn faulted(fault: Fault) -> Refusal {
    match fault {
        Fault::Unknown => Refusal::ComponentNotFound,
        Fault::Header => Refusal::UnknownImage,
        Fault::Empty => Refusal::BadHeader,
        Fault::Short => Refusal::StreamRead,
        Fault::Pixels => Refusal::BadImage,
        Fault::Argument => Refusal::InvalidArgument,
        Fault::Overflow => Refusal::ValueOverflow,
        Fault::Memory => Refusal::OutOfMemory,
        Fault::Nothing => Refusal::FrameMissing,
        Fault::Range => Refusal::ValueOutOfRange,
        Fault::Buffer => Refusal::InsufficientBuffer,
        Fault::MetadataHeader => Refusal::BadMetadataHeader,
        Fault::MetadataShape => Refusal::UnexpectedSize,
        Fault::Failed => Refusal::Failed,
        Fault::Interface => Refusal::NoInterface,
    }
}
