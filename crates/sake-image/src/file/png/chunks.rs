//! 塊の並びの読み取り。


/// 塊から拾った中身。
#[derive(Clone, Debug, Default)]
pub(super) struct Chunks<'a> {
    pub(super) header: Option<[u8; 13]>,
    pub(super) palette: Option<&'a [u8]>,
    /// パレットの塊の、ファイルの中の始まり。塊が無ければ 0。
    pub(super) colors: usize,
    /// 画素より前の透明色。
    pub(super) clear: Option<&'a [u8]>,
    /// 画素より前の解像度。
    pub(super) density: Option<[u8; 9]>,
    /// 画素の流れ。
    pub(super) pixels: Vec<u8>,
    /// 画素の塊の見出しがあるか。
    pub(super) reached: bool,
    /// 流れを渡す切れ目 (それまでのバイト数)。
    pub(super) seams: Vec<usize>,
    /// 初めの画素の塊の、ファイルの中の始まり。
    pub(super) start: usize,
    /// 初めの画素の塊の終わり (次の塊の長さと名前も)。途中で終わる塊なら `None`。
    pub(super) end: Option<usize>,
    /// 画素の流れを途中まで読んだ所で、揃った行を作るか。
    pub(super) partial: bool,
}
