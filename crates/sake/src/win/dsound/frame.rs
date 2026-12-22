//! 音のフレーム (全チャンネルの一組の値) の境に揃えた長さと位置。Windows 実機 guest/dsodd.golden:
//! CreateSoundBuffer はフレームの途中で終わる長さを次の境まで伸ばし、位置はフレームの頭に下げて答える。

/// フレームの倍数の、バッファの長さ (バイト)。[`FrameLen::covering`] だけが作るので、途中で終わるフレームを持つバッファは無い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FrameLen(u32);

impl FrameLen {
    /// `bytes` を入れられる、`block` バイトのフレームの倍数で最も短い長さ。`block` が 0 なら `bytes`。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `None`
    /// - 後: `bytes` 以上で、差が 1 フレームより短い倍数 @test(sake::guests dsodd::the_default_host_matches_windows) @kani(dsound_frame_len)
    ///
    /// 篩型で絞らない: 長さはどの値でも (余りを足すだけ)
    #[flux_rs::spec(fn(u32, u16) -> Option<FrameLen>)]
    pub(super) fn covering(bytes: u32, block: u16) -> Option<FrameLen> {
        let block = u32::from(block).max(1);
        bytes.checked_next_multiple_of(block).map(FrameLen)
    }

    /// # 契約
    /// - 後: バイト数 @kani(dsound_frame_len)
    ///
    /// 篩型で絞らない: 長さはどの値でも (取り出すだけ)
    #[flux_rs::spec(fn(FrameLen) -> u32)]
    pub(crate) const fn get(self) -> u32 {
        self.0
    }
}

/// `position` を含む、`block` バイトのフレームの頭。`block` が 0 なら `position`。
///
/// # 契約
/// - 後: `position` 以下で、差が 1 フレームより短い倍数 @test(sake::guests dsodd::the_default_host_matches_windows) @kani(dsound_frame_start)
///
/// 篩型で絞らない: 位置はどの値でも (余りを引くだけ)
#[flux_rs::spec(fn(u32, u16) -> u32)]
pub(super) fn start(position: u32, block: u16) -> u32 {
    let block = u32::from(block).max(1);
    position.saturating_sub(position.checked_rem(block).unwrap_or(0))
}
