# msacm32 を Windows 実機で測った規則

## 駆動部 (guest/dxsound.golden、CI の Windows、体験版 4907)

- acmDriverEnum は Windows に初めから入っている六つを決まった順で渡し、呼び返しが FALSE なら止まる
- 形式の番号 0x11 (IMA ADPCM) を持つ駆動部は一つ。説明 (ACMDRIVERDETAILSA) と形式の種類 (ACMFORMATTAGDETAILSA) は golden の表
- 最後のエラー: msacm32.dll の中にある PCM の変換は変えない。別のファイルにある他の五つは、説明を聞く・開く・形式を聞く・閉じる度に
  0 にする。列挙が終わると 0 になる
