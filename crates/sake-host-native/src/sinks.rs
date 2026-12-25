//! 音とブラウザーの部品の受け口。端末には聞かせる所も見せる所も無いので受け取るだけにする。

use sake::host::{Browser, Page, Sound, Speaker};

use super::NativeHost;

impl Browser for NativeHost {
    // コマンドの実ホストは HTML を描く所を持たない。部品の変化はゲストへ何も返さないので、捨ててもゲストの振る舞いは
    // 変わらない (受け取るのは公開の接続 sake::session::Session の出力)。
    /// # 契約
    /// - 後: 何もしない (端末の実ホストには HTML の表示先が無い) @test(the_command_records_replays_and_minimizes_a_native_run)
    /// - 変える: なし
    fn page(&mut self, _page: Page) {}
}

impl Speaker for NativeHost {
    // コマンドの実ホストは音の装置を持たない。鳴らした音はゲストへ何も返さないので、捨てても
    // ゲストの振る舞いは変わらない (音を受け取るのは公開の接続 sake::session::Session の出力)。
    /// # 契約
    /// - 後: 何もしない (端末の実ホストには音の出力が無い) @test(the_command_records_replays_and_minimizes_a_native_run)
    /// - 変える: なし
    fn sound(&mut self, _sound: Sound) {}
}
