# WinHTTP の、Windows 実機で測った規則

実機の出力 (`guest/<名前>.golden`) から決めた規則。規則を変えるときは golden を測り直す。
CI のランナーとの違いは `scripts/ci/windows-2025/<名前>.diff` に置く。

## WinHttpGetIEProxyConfigForCurrentUser (guest/netmisc.golden、808、2026-12-22、体験版 35b2)

設定を変えていない利用者では自動検出が TRUE、三つの
文字列は NULL で、最後のエラーは 0 になる。NULL の受け取り先は FALSE と ERROR_INVALID_PARAMETER。
