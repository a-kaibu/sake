//! 引数の拒み方。HRESULT への訳は sake-windowscodecs が行う。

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
