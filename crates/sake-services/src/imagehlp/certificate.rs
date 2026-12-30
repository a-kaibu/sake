//! imagehlp の ImageGetCertificateHeader・ImageGetCertificateData・ImageEnumerateCertificates・ImageAddCertificate・ImageRemoveCertificate。
//!
//! 全て Windows 実機 (guest/imagecert.golden) で測った。像の読み方と書き換えは [`sake_imagehlp_core::cert`]。
//! 関数はファイルの全体を読んでから答え、足すのと外すのは新しい中身を書き、短くなれば長さを切る。失敗はファイルの位置を動かさず、
//! 成功した足すと外すは位置を新しい終わりにする。

mod answer;
mod flow;
mod job;

use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{Flags, Handle, Index};
use sake::win::ctx::Ctx;
use sake_imagehlp_core::cert::Wanted;

use crate::imagehlp::Imagehlp;
use sake_imagehlp_core::cases::ImagehlpCase;

pub(super) use flow::{READS, refused};
pub use job::Job;

use flow::start;
use job::Call;

/// ImageGetDigestStream の読み込みを出して待たせる。
///
/// # 契約
/// - 拒む: [`start`] の拒むもの
/// - 後: 読み終えた中身を [`crate::imagehlp::digest::begin`] に渡す @test(sake::guests imagedigest::the_default_host_matches_windows)
pub(super) fn start_digest(ctx: &mut Ctx<'_, '_, Imagehlp>, file: Handle, level: u32, sink: u32, handle: u32) -> Result<Reply, End> {
    start(ctx, "ImageGetDigestStream", file, Call::Digest { level, sink, handle })
}

/// 証明書の関数。
pub static APIS: [Api; 5] = [
    api!(Imagehlp, "ImageGetCertificateHeader", portable header),
    api!(Imagehlp, "ImageGetCertificateData", portable data),
    api!(Imagehlp, "ImageEnumerateCertificates", portable enumerate),
    api!(Imagehlp, "ImageAddCertificate", portable add),
    api!(Imagehlp, "ImageRemoveCertificate", portable remove),
];

/// `ImageGetCertificateHeader(ファイル, 番号, 見出しの出力先)`。
///
/// # 契約
/// - 拒む: [`start`] の拒むもの
/// - 後: 出力先が NULL かファイルが使えなければ ERROR_INVALID_PARAMETER。他は項目の先頭 12 バイトを写して TRUE @test(sake::guests imagecert::the_default_host_matches_windows)
fn header(ctx: &mut Ctx<'_, '_, Imagehlp>, (file, index, out): (Handle, Index, Va)) -> Result<Reply, End> {
    if out.get() == 0 {
        return refused(ctx);
    }
    start(ctx, "ImageGetCertificateHeader", file, Call::Header { index: index.0, out })
}

/// `ImageGetCertificateData(ファイル, 番号, 出力先, 長さ)`。
///
/// # 契約
/// - 拒む: [`start`] の拒むもの
/// - 後: 長さが NULL かファイルが使えなければ ERROR_INVALID_PARAMETER。出力先が NULL か短ければ ERROR_INSUFFICIENT_BUFFER で長さを書き、他は項目を写す @test(sake::guests imagecert::the_default_host_matches_windows)
fn data(ctx: &mut Ctx<'_, '_, Imagehlp>, (file, index, out, length): (Handle, Index, Va, Va)) -> Result<Reply, End> {
    if length.get() == 0 {
        return refused(ctx);
    }
    start(ctx, "ImageGetCertificateData", file, Call::Data { index: index.0, out, length })
}

/// `ImageEnumerateCertificates(ファイル, 型, 数の出力先, 番号の出力先, 番号の数)`。
///
/// # 契約
/// - 拒む: [`start`] の拒むものと、5 から 0xFD の型は `Unsupported`
/// - 後: 数の出力先が NULL か、型が 0xFE か 0xFF より大きければ ERROR_INVALID_PARAMETER で何も書かない。他は合う項目の数と番号 @test(sake::guests imagecert::the_default_host_matches_windows)
fn enumerate(ctx: &mut Ctx<'_, '_, Imagehlp>, (file, kind, count, indices, room): (Handle, Flags, Va, Va, Index)) -> Result<Reply, End> {
    const API: &str = "ImageEnumerateCertificates";
    if count.get() == 0 {
        return refused(ctx);
    }
    if Wanted::of(kind.0).map_err(|_| unsupported(API, ImagehlpCase::CertificateType))? == Wanted::Refused {
        return refused(ctx);
    }
    start(ctx, API, file, Call::Enumerate { kind: kind.0, count, indices, room: room.0 })
}

/// `ImageAddCertificate(ファイル, 項目, 番号の出力先)`。
///
/// # 契約
/// - 拒む: [`start`] の拒むもの。読めない項目は access violation の答え
/// - 後: 項目か出力先が NULL かファイルが使えなければ ERROR_INVALID_PARAMETER。他は項目を足した像を書いて、番号を書く @test(sake::guests imagecert::the_default_host_matches_windows)
fn add(ctx: &mut Ctx<'_, '_, Imagehlp>, (file, certificate, index): (Handle, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ImageAddCertificate";
    if certificate.get() == 0 || index.get() == 0 {
        return refused(ctx);
    }
    let length = match ctx.read_or_raise::<[u8; 4]>(certificate)? {
        Ok(length) => u32::from_le_bytes(length),
        Err(raised) => return Ok(raised),
    };
    if length > LARGEST_CERTIFICATE {
        return Err(unsupported(API, ImagehlpCase::HugeCertificateFile));
    }
    let certificate = match ctx.read_vec_or_raise(certificate, host_len(length))? {
        Ok(certificate) => certificate,
        Err(raised) => return Ok(raised),
    };
    start(ctx, API, file, Call::Add { certificate, index })
}

/// 足せる項目の長さの上限。
const LARGEST_CERTIFICATE: u32 = 0x100_0000;

/// `ImageRemoveCertificate(ファイル, 番号)`。
///
/// # 契約
/// - 拒む: [`start`] の拒むもの
/// - 後: ファイルが使えないか、番号の項目が無いか、詰められなければ ERROR_INVALID_PARAMETER。他は項目を外した像を書いて TRUE @test(sake::guests imagecert::the_default_host_matches_windows)
fn remove(ctx: &mut Ctx<'_, '_, Imagehlp>, (file, index): (Handle, Index)) -> Result<Reply, End> {
    start(ctx, "ImageRemoveCertificate", file, Call::Remove { index: index.0 })
}
