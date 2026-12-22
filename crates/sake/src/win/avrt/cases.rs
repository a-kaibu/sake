//! avrt の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// avrt の、扱わない使い方。
    AvrtCase, Avrt {
        EmptiedGroup = "全てのスレッドが抜けた組の番号",
        GroupOfOtherTask = "別の仕事の組の番号",
        GroupsRunOut = "仕事の組かハンドルを使い切った",
        OtherThreadsHandle = "別のスレッドが入ったときのハンドルで外す",
        RegisteredTask = "Pro Audio と Audio の他の、Windows に登録のある仕事の名前",
        SecondTaskRefused = "既に仕事に入ったスレッドの、別の理由でも拒まれる仕事",
        UnreadableIndex = "読めないか書けない組の番号の置き場",
        UnreadableTask = "NULL か読めない仕事の名前",
    }
}
