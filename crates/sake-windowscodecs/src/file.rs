//! 名前で開くファイル (IWICStream::InitializeFromFilename と、ファイルから作るデコーダー)。
//!
//! 全て Windows 実機 (guest/wicstream.golden) で測った。
//! - 読むためだけに開き、ほかの読み手だけを許す。書き手のいるファイルは ERROR_SHARING_VIOLATION。
//! - 開けば最後のエラーは 0、開けなければ CreateFileW のエラーで、答えはその HRESULT。
//! - アクセスの 0 は何も開かずに、呼び出す前の最後のエラーの HRESULT を返す。
//!
//! 中身は開いたときに全て読む。開いている間は書き手がいないので、Windows が後から読む中身と同じ。

use sake_save::Save;
use std::rc::Rc;

use super::Windowscodecs;
use super::cases::WindowscodecsCase;
use super::decoder;
use super::flow::{self, Flow, Held};
use super::needs;
use super::hresult::of_windows;
use sake::end::End;
use sake::guest::Va;
use sake::win::api::{Dll, unsupported};
use sake::win::ctx::Ctx;
use sake::win::leaf::Finished;
use sake::win::error::WinError;
use sake::win::kernel32::file::{Started, Unstarted};
use sake::win::ole32::com::S_OK;
use sake::win::ole32::flow::Spot;
use sake::win::{Answered, Pending, Reply, Whole, state};

/// GENERIC_READ。
const GENERIC_READ: u32 = 0x8000_0000;

/// ファイルを読み終えたらすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Purpose {
    /// 番号の流れをファイルの流れにする (IWICStream::InitializeFromFilename)。
    #[save(1)]
    Stream(#[save(1)] u32),
    /// デコーダーを作り、番地へ書く (IWICImagingFactory::CreateDecoderFromFilename)。
    #[save(2)]
    Decoder(#[save(1)] Va),
    /// [`Purpose::Decoder`] を WICDecodeMetadataCacheOnLoad で。
    #[save(3)]
    Loaded(#[save(1)] Va),
}

impl Purpose {
    /// 呼ばれた関数。
    const fn api(self) -> &'static str {
        match self {
            Purpose::Stream(_) => "IWICStream::InitializeFromFilename",
            Purpose::Decoder(_) | Purpose::Loaded(_) => "IWICImagingFactory::CreateDecoderFromFilename",
        }
    }
}


/// 番地 `name` の UTF-16 の名前のファイルを読むために開き、読み込みを出してスレッドを止める。
///
/// # 契約
/// - 拒む: 書くアクセス、空のファイル、ディレクトリなどの開けないファイル、最後のエラーが 0 のときのアクセスの 0 なら `End`
/// - 後: 開けなければ CreateFileW のエラーを最後のエラーにして、その HRESULT。アクセスの 0 は前の最後のエラーの HRESULT。他は読み終えたら [`read`] で答える @test(sake::guests wicstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ファイルを開いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, Va, u32, Purpose) -> Result<Reply, End>)]
pub(super) fn opened(ctx: &mut Ctx<'_, '_, Windowscodecs>, name: Va, access: u32, purpose: Purpose) -> Result<Reply, End> {
    let api = purpose.api();
    if access == 0 {
        let before = ctx.last_error()?;
        return if before == 0 { Err(unsupported(api, WindowscodecsCase::FileAccess)) } else { Ok(Reply::Return(of_windows(before))) };
    }
    if access != GENERIC_READ {
        return Err(unsupported(api, WindowscodecsCase::FileAccess));
    }
    let error = match needs::open_file(ctx, api, name)? {
        Ok(Ok(Started::Reading(io, file))) => {
            ctx.dll_mut().reads.insert(io, purpose);
            return Ok(Reply::Block(Pending::Whole { io, file, reader: Whole::Leaf(Dll::Windowscodecs), answer: None }));
        }
        Ok(Ok(Started::Missing)) => WinError::FILE_NOT_FOUND,
        Ok(Err(Unstarted::NoDirectory)) => WinError::PATH_NOT_FOUND,
        Ok(Err(Unstarted::Shared)) => WinError::SHARING_VIOLATION,
        Ok(Ok(Started::Empty) | Err(Unstarted::Unopenable | Unstarted::TooLarge | Unstarted::NoResources)) => return Err(unsupported(api, WindowscodecsCase::UnopenableFile)),
        Err(reply) => return Ok(reply),
    };
    ctx.fail(error, of_windows(error.number()))
}

/// ファイルを読み終えた。開いたまま持ち、答えを決める。
///
/// # 契約
/// - 拒む: 問い合わせかファイルが表に無い、または失敗か取消の終端なら `End`
/// - 後: 流れならファイルの上の流れになって S_OK、デコーダーなら [`decoder::from_file`] の答え。最後のエラーは 0 @test(sake::guests wicstream::the_default_host_matches_windows) @test(sake::guests wicdecoder::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 問い合わせを忘れた後で止まる
///
/// 篩型で絞らない: 切れ端はどの長さでも (写すだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, Finished) -> Result<Answered, End>)]
pub(super) fn read_through(ctx: &mut Ctx<'_, '_, Windowscodecs>, Finished { io, file, outcome, data }: Finished<'_>) -> Result<Answered, End> {
    let purpose = ctx.dll_mut().reads.remove(&io).ok_or(state("読んでいる絵のファイルが表に無い"))?;
    let api = purpose.api();
    let bytes: Rc<[u8]> = Rc::from(needs::file_bytes(ctx, file, outcome, data)?.ok_or(unsupported(api, WindowscodecsCase::UnopenableFile))?);
    match purpose {
        Purpose::Stream(number) => {
            if flow::flow(ctx.dll(), number)? != Flow::New {
                return Err(unsupported(api, WindowscodecsCase::StreamSetTwice));
            }
            flow::set_flow(ctx.dll_mut(), number, Flow::File(Spot::At(0)))?;
            ctx.dll_mut().held.insert(number, Held { key: file, bytes });
            Ok(Answered { value: S_OK, error: WinError::SUCCESS })
        }
        Purpose::Decoder(out) => {
            let number = decoder::file_flow(ctx.dll_mut(), Held { key: file, bytes })?;
            Ok(Answered { value: decoder::from_file(ctx, api, number, out, false)?, error: WinError::SUCCESS })
        }
        Purpose::Loaded(out) => {
            let number = decoder::file_flow(ctx.dll_mut(), Held { key: file, bytes })?;
            Ok(Answered { value: decoder::from_file(ctx, api, number, out, true)?, error: WinError::SUCCESS })
        }
    }
}
