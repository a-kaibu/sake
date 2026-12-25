//! bcryptprimitives の関数が止める、扱わない使い方。

sake::cases! {
    /// bcryptprimitives の、扱わない使い方。
    BcryptprimitivesCase {
        UnwritableRandom = "書けない受け取り先の ProcessPrng (Windows で測っていない)",
    }
}
