//! ゲストの源のメソッドを呼ぶ。

use super::*;
use sake_winapi::invoke::{Argument, Invoke};

/// 源 `source` の `slot` 番目の方法の番地と、this を先頭に足した引数。
///
/// # 契約
/// - 拒む: 源の表を読めなければ access violation の答え
/// - 後: 引数の先頭は源 @test(sake::guests wicguest::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
pub(super) fn method(ctx: &mut Ctx<'_, '_, Windowscodecs>, source: u32, slot: u32, args: Vec<Arg>) -> Result<(u32, Vec<Arg>), Halt> {
    let target = ctx.method_at(ComObject(source), slot)?.map_err(Halt::Answer)?;
    Ok((target, core::iter::once(Arg::Value(source)).chain(args).collect()))
}

/// 源 `source` の `slot` 番目の方法を引数 `args` で呼び、戻ったら `step` を続ける。
///
/// # 契約
/// - 拒む: 源の表を読めなければ access violation の答え
/// - 後: 方法の呼び出し @test(sake::guests wicguest::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
pub(super) fn asked(ctx: &mut Ctx<'_, '_, Windowscodecs>, source: u32, slot: u32, args: Vec<Arg>, step: Step) -> Result<Reply, Halt> {
    let (target, args) = method(ctx, source, slot, args)?;
    Ok(sake::win::leaf::call(ctx, target, args, &super::super::Next::Source(step)))
}

/// 源 `source` の `slot` 番目の方法を引数 `args` で呼び、その答えをそのまま返す。
///
/// # 契約
/// - 拒む: 源の表を読めなければ access violation の答え
/// - 後: 方法の呼び出し @test(sake::guests wicguest::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
pub(super) fn passed(ctx: &mut Ctx<'_, '_, Windowscodecs>, source: u32, slot: u32, args: Vec<Arg>) -> Result<Reply, Halt> {
    let (target, args) = method(ctx, source, slot, args)?;
    Ok(Reply::Call(Callback { target, args, then: Then::Result }))
}

/// 源のインターフェイス `iid` を尋ねる。源が WIC の物なら、尋ねた後の続きをそのまま行う。
///
/// 切り抜き・向き・大きさ・形式の変換器・ビットマップの上に重ねた物の測定 (guest/wicstack.golden) では、内側の物に尋ねた答えは
/// ゲストの源に届かない。
///
/// # 契約
/// - 拒む: [`asked`] と [`returned`] の拒むもの
/// - 後: ゲストの作った源なら QueryInterface の呼び出し。WIC の物なら、尋ねずに次の呼び出し @test(sake::guests wicguest::the_default_host_matches_windows) @test(sake::guests wicstack::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
pub(super) fn queried(ctx: &mut Ctx<'_, '_, Windowscodecs>, source: u32, iid: [u8; 16], step: Step) -> Result<Reply, Halt> {
    if ctx.dll().objects.kind_ref(source).is_some() {
        return returned(ctx, step, E_NOINTERFACE, &[]);
    }
    asked(ctx, source, QUERY_INTERFACE, vec![Arg::Block(iid.to_vec()), Arg::Block(vec![0; 4])], step)
}

/// 源の大きさを聞く。
///
/// # 契約
/// - 拒む: [`asked`] の拒むもの
/// - 後: GetSize の呼び出し @test(sake::guests wicguest::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
pub(super) fn sized(ctx: &mut Ctx<'_, '_, Windowscodecs>, source: u32, step: Step) -> Result<Reply, Halt> {
    asked(ctx, source, GET_SIZE, vec![Arg::Block(vec![0; 4]), Arg::Block(vec![0; 4])], step)
}

/// [`sized`] の答え。
///
/// # 契約
/// - 拒む: 渡した場所が無ければ `End`
/// - 後: 源の書いた大きさ @test(sake::guests wicguest::the_default_host_matches_windows)
pub(super) fn size_in(contents: &[Vec<u8>]) -> Result<Size, Halt> {
    let [width, height] = contents else { return Err(state("GetSize に渡した場所").into()) };
    let word = |bytes: &[u8]| bytes.first_chunk().map(|word| u32::from_le_bytes(*word)).ok_or(state("GetSize に渡した場所"));
    Ok(Size { width: word(width)?, height: word(height)? })
}

/// GetPixelFormat の答えの形式。
///
/// # 契約
/// - 拒む: 渡した場所が無ければ `End`、知らない形式なら `UnmeasuredFormat` で止まる
/// - 後: 源の書いた形式 @test(sake::guests wicguestconv::the_default_host_matches_windows)
pub(super) fn format_in(api: &'static str, contents: &[Vec<u8>]) -> Result<Format, Halt> {
    let guid = contents.first().and_then(|bytes| bytes.first_chunk()).ok_or(state("GetPixelFormat に渡した場所"))?;
    Ok(format_of(*guid).ok_or(unsupported(api, WindowscodecsCase::UnmeasuredFormat))?)
}

/// HRESULT が失敗か。
///
/// # 契約
/// - 後: 最上位のビット @test(sake::guests wicguest::the_default_host_matches_windows)
pub(super) const fn failed(result: u32) -> bool {
    result & 0x8000_0000 != 0
}

/// WICRect の四つの語のバイト。
///
/// # 契約
/// - 後: X・Y・Width・Height の順の 16 バイト @test(sake::guests wicguest::the_default_host_matches_windows)
pub(super) fn rect_bytes(words: [u32; 4]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}

/// ゲストの呼び出しの頼み `invoke` を、戻ったら `step` を続けて呼ぶ。
///
/// # 契約
/// - 後: 呼び出しの答え @test(sake::guests wicguestbmp::the_default_host_matches_windows) @test(sake::guests wicguestpal::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 呼び出しの続きを積むために借りる
pub(super) fn invoked(ctx: &mut Ctx<'_, '_, Windowscodecs>, invoke: Invoke, step: Step) -> Reply {
    let args = invoke.args.into_iter().map(|argument| match argument {
        Argument::Value(value) => Arg::Value(value),
        Argument::LongPtr(value) => Arg::Exact(value),
        Argument::Block(bytes) => Arg::Block(bytes),
    });
    sake::win::leaf::call(ctx, invoke.target, args.collect(), &crate::Next::Source(step))
}
