//! libz の呼び出しの判断: ゲストの `z_stream` の欄の配置と、長い入力と出力を区切って解く順。macOS 26 の記録 (kikizake の
//! mac/objc/zlib) と同じ。

pub mod pass;
pub mod stream;

/// ゲストが見る libz の版。
pub const VERSION: &[u8] = b"1.2.12\0";

/// `inflateInit_` の戻り値。版の文字列の初めの字 (`None` は NULL) と構造体の大きさを見てから、流れの番地を見る。
///
/// # 契約
/// - 後: 版が違えば `Z_VERSION_ERROR`、そうでなく番地が 0 なら `Z_STREAM_ERROR` @test(init_checks_the_version_before_the_stream)
#[must_use]
pub fn init_refusal(version: Option<u8>, size: u32, at: u64) -> Option<i32> {
    let ours = VERSION.first().copied();
    if version.is_none() || version != ours || usize::try_from(size) != Ok(stream::SIZE) {
        Some(VERSION_ERROR)
    } else {
        (at == 0).then_some(STREAM_ERROR)
    }
}

/// `Z_OK`。
pub const OK: i32 = 0;
/// `Z_STREAM_ERROR`。
pub const STREAM_ERROR: i32 = -2;
/// `Z_BUF_ERROR`。
pub const BUF_ERROR: i32 = -5;
/// `Z_VERSION_ERROR`。
pub const VERSION_ERROR: i32 = -6;

#[cfg(test)]
mod tests;
