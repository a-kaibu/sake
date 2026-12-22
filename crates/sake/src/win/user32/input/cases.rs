//! 入力の機器 (SendInput・生の入力・装置の知らせ・タッチ) の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// 入力の機器の、扱わない使い方。
    InputCase, Input {
        FineTouch = "TWF_FINETOUCH の RegisterTouchWindow (Windows で測っていない)",
        ForeignNotice = "渡していないか除いた装置の知らせのハンドル (Windows で測っていない)",
        ImeInput = "IME の入力",
        InputsOver1024 = "1024 個を超える INPUT",
        ManyRawDevices = "一度に 64 個を超える生の入力の機器の登録",
        NoticeFlags = "測っていない装置の知らせの旗 (サービスの受け手など)",
        NoticeHandlesExhausted = "尽きた装置の知らせのハンドル",
        NoticeKind = "測っていない装置の知らせの種類 (DBT_DEVTYP_HANDLE など)",
        OtherInputType = "INPUT_HARDWARE と知らない種類の INPUT",
        OtherKeyEventFlags = "KEYEVENTF_SCANCODE と知らない KEYEVENTF の組",
        OtherMouseEvent = "画面の内の位置への動きかボタンかホイールの一つ以外の MOUSEEVENTF (相対の移動・XBUTTON・横のホイール・組)",
        OtherThreadsRawInput = "別のスレッドが取り出した WM_INPUT の中身 (Windows で測っていない)",
        RawDataCommand = "RID_INPUT・RID_HEADER でない GetRawInputData (Windows で測っていない)",
        RawDeviceSize = "大きさか数の足りない GetRegisteredRawInputDevices (Windows で測っていない)",
        RawPageOnlyInput = "RIDEV_PAGEONLY の登録だけに当たる機器の入力 (Windows で測っていない)",
        RawSinkInBackground = "前面でないプロセスの RIDEV_INPUTSINK の登録への入力 (Windows で測っていない)",
        RawWithoutFocus = "フォーカスの無いスレッドへの、受け手が NULL の生の入力",
        ScanCodeOver8Bits = "8 ビットを超える走査コード",
        TimedInput = "時刻を指定した INPUT",
        UnicodeWithVirtualKey = "仮想キーか拡張キーを伴う KEYEVENTF_UNICODE",
        UnmeasuredRawFlags = "測っていない生の入力の登録の旗の組",
        UnreadableNoticeFilter = "読めない装置の知らせの絞り込み",
        UnreadableRawDevices = "読めない生の入力の登録の並び",
        UnwritableTouchFlags = "書けないタッチの旗の受け取り先",
        VirtualKeyAbove255 = "256 以上の仮想キー",
        WheelOver16Bits = "16 ビットを超えるホイールの量",
    }
}
