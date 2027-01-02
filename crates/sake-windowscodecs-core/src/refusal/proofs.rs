//! 失敗の HRESULT の性質。

use sake_image::Fault;

use super::{Refusal, code, faulted, of_windows};

/// 失敗の答えはどれも失敗の HRESULT で、互いに違う。
#[kani::proof]
#[kani::unwind(12)]
fn wic_refusals_are_failures() {
    let all = [
        Refusal::InvalidArgument,
        Refusal::NoInterface,
        Refusal::OutOfMemory,
        Refusal::ValueOverflow,
        Refusal::WrongState,
        Refusal::NotInitialized,
        Refusal::AlreadyLocked,
        Refusal::PaletteUnavailable,
        Refusal::UnsupportedPixelFormat,
        Refusal::ComponentNotFound,
        Refusal::InsufficientBuffer,
        Refusal::ValueOutOfRange,
        Refusal::NotImplemented,
        Refusal::AccessDenied,
        Refusal::InvalidHandle,
        Refusal::NegativeSeek,
        Refusal::SeekError,
        Refusal::MediumFull,
        Refusal::UnknownImage,
        Refusal::BadHeader,
        Refusal::StreamRead,
        Refusal::BadImage,
        Refusal::FrameMissing,
        Refusal::UnsupportedOperation,
        Refusal::NoThumbnail,
        Refusal::PropertyNotFound,
        Refusal::PropertyNotSupported,
        Refusal::InvalidQuery,
        Refusal::UnexpectedMetadata,
        Refusal::RootOnly,
        Refusal::InvalidQueryCharacter,
        Refusal::TypeMismatch,
        Refusal::TypeOverflow,
        Refusal::UnexpectedSize,
        Refusal::TooManyLines, Refusal::SourceRectMismatch,
    ];
    let (a, b): (usize, usize) = (kani::any(), kani::any());
    kani::assume(a < all.len() && b < all.len());
    assert!(code(all[a]) >> 31 == 1);
    assert!((a == b) == (code(all[a]) == code(all[b])));
    let error: u32 = kani::any();
    assert_eq!(of_windows(error), 0x8007_0000 | (error & 0xffff));
}

/// 全ての読めない訳で: 答えは失敗の HRESULT で、違う訳は違う答え。
#[kani::proof]
#[kani::unwind(2)]
fn wic_faults_are_failures() {
    const FAULTS: [Fault; 14] = [Fault::Unknown, Fault::Header, Fault::Empty, Fault::Short, Fault::Pixels, Fault::Argument, Fault::Overflow, Fault::Memory, Fault::Nothing, Fault::Range, Fault::MetadataHeader, Fault::MetadataShape, Fault::Failed, Fault::Interface];
    let (a, b): (usize, usize) = (kani::any(), kani::any());
    kani::assume(a < FAULTS.len() && b < FAULTS.len());
    let (one, other) = (code(faulted(FAULTS[a])), code(faulted(FAULTS[b])));
    assert!(one >= 0x8000_0000);
    assert_eq!(one == other, a == b);
}
