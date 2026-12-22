# winmm を Windows 実機で測った規則

## mciGetErrorStringA (guest/mcierror.golden、文は CI の英語版 Windows、番号の範囲は 808、2026-12-21、体験版 2199)

- 文は winmm の文字列の資源をそのまま写す。0x100 より前は waveOut の文、0x200 からは MCI の言葉、0x401 から後ろにも文がある。
- 高いワードが 0 でなければ、低いワードに依らず 0x116 の文 (ドライバのエラー)。
- 文の無い番号は空の文字列を書いて FALSE。最後のエラーは、資源の同じ 16 個の組に文が一つでもあれば変わらず、無ければ 0x716。
- 大きさが足りなければ終わりの 0 を含めて収まるだけ写して TRUE。大きさ 1 は空の文字列で FALSE。大きさ 0 は終わりの 0 を付けずに文を全て写して TRUE。出力 NULL は FALSE。

## 装置の数 (guest/oncewavein.golden、808、2026-12-22、体験版 35b2)

- waveOutGetNumDevs と waveInGetNumDevs は、合わせてプロセスで初めの一度だけ最後のエラーを 0 にし、以後は変えない。
