# imm32 (IME の入力文脈) の測定

## ImmGetContext・ImmAssociateContext・ImmReleaseContext (immctx.golden、2026-12-20)

英語版 Windows (CI) と日本語版 Windows (808) で同じ出力。

- ImmGetContext(自分のウィンドウ) は NULL でない入力文脈 (スレッドの既定) を返し、最後のエラーは変えない (1234 のまま)。
- ImmAssociateContext(ウィンドウ, NULL) は前の入力文脈 (既定) を返し、最後のエラーを 0 にする。
  - もう一度外すと NULL を返し、最後のエラーは変えない (付け替えが起きないときは変えない)。
  - 外した後の ImmGetContext は NULL。
- ImmAssociateContext(ウィンドウ, 前の入力文脈) は NULL (前は外していた) を返し、最後のエラーを 0 にする。後の ImmGetContext は付け直した入力文脈。
- ImmReleaseContext は TRUE を返し、最後のエラーは変えない。同じ入力文脈を二度返しても TRUE。
- ImmAssociateContext(NULL, NULL) は NULL を返し、最後のエラーは変えない。
