//! 16 ビットのプログラムの、扱わない使い方。

sake_core::cases! {
    /// 16 ビットのプログラムの、扱わない使い方。
    Win16Case {
        PointerOutside = "far ポインターが指すセグメントが無いか、セグメントの外を指す",
        MessageShape = "16 ビットと 32 ビットの形の対応が表に無いウィンドウメッセージ",
        NotAnsi = "実行ファイルのパスかコマンド行に、プロセスの ANSI コードページに無い文字がある",
        SystemModule = "Windows のシステムの DLL の GetModuleHandle",
        LaterFormat = "wsprintf の、32 ビットの Windows で増えた書式 (`%S`・`%ls`・`%I64d` など)",
        ObjectKind = "GetObject の、対応の表に無い種類のもの",
        NegativeCount = "点の数が負の Polyline",
        TimerProcedure = "16 ビットのタイマーの手続きを渡した SetTimer",
        FloatingPointFunction = "__FPMATH の、持っていない番号の仕事",
    }
}
