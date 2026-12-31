//! quartz の関数が止める、扱わない使い方。

sake_core::cases! {
    /// quartz の、扱わない使い方。
    QuartzCase {
        WaitWithoutNotices = "通知を止めた (AM_MEDIAEVENT_NONOTIFY) グラフの WaitForCompletion",
        NoticesDropped = "出来事の残る列がある時の AM_MEDIAEVENT_NONOTIFY",
        NotAnEvent = "出来事のイベントでないハンドル、またはイベントの無いグラフの GetEvent",
        NotGraph = "フィルタグラフでないポインタ",
        NullInterfaceOut = "照会の出力先か IID が NULL",
        NotMidi = "MIDI でないファイルの RenderFile (他の種類のファイルのフィルタは持たない)",
        MidiDivision = "分け方が 0 か、一秒の枚数が 20・24・25・29・30 でない MIDI ファイル",
        MidiTooLong = "終わりの時刻が 64 ビットのナノ秒に収まらない MIDI ファイル",
        UnopenableFile = "無いの他の理由で開けないか、読む途中で変わったファイルの RenderFile",
        PlayList = "NULL でない再生の並び (予約の引数) の RenderFile",
        SecondRender = "音楽を読み込んだフィルタグラフへの二度目の RenderFile",
        EmptyGraph = "音楽を読み込んでいないフィルタグラフの再生と一時停止",
        ChangedWhileWaiting = "WaitForCompletion の間に別のスレッドが止めるか解放したフィルタグラフ",
        BrokenMovie = "壊れた MPEG-1 の動画",
        AbsentStream = "システムヘッダにある映像か音が中身に無い動画",
        MovieShape = "画素が正方形でないか、一秒 60 枚の動画",
        UntimedMovie = "映像か音に時刻の書かれていない動画",
        UnmeasuredInterface = "フィルタグラフが答えるか測っていない IID",
    }
}
