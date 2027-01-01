# avrt (時間を守る仕事) の測定

## 登録のある仕事の名前 (avrttasks.golden、2027-01-01、Windows Server 2025 の CI)

- 入っている間の GetThreadPriority は "Games" が 11、"Playback" が 12、"Distribution" が 13、"Capture" と "Window Manager" が 14、
  "DisplayPostProcessing" が 18。"Low Latency" はこの Windows に登録が無く ERROR_INVALID_TASK_NAME になるので、sake は止まる。
- 別の仕事の組の番号、全て抜けた組の番号は、渡していない番号と同じ ERROR_INVALID_TASK_INDEX。入っているスレッドも、番号や名前の誤りが先で、
  入れる組なら ERROR_THREAD_ALREADY_IN_TASK。
- "Pro Audio" と "Audio" の優先度は、同じ実機でもプロセスごとに 15 と 18、13 と 15 を答えた。sake は avrtset.golden の 15 と 13 を答える。

## AvSetMmThreadCharacteristicsA・AvRevertMmThreadCharacteristics (avrtset.golden、2026-12-22、日本語版 Windows 808)

- LoadLibraryA("avrt.dll") は最後のエラーを変えず、一緒に読み込まれるのは sechost.dll だけ。仕事に入っても増えるモジュールは無い。
- 仕事に入る成功は最後のエラーを変えない。番号の置き場が 0 なら新しい組の 0 でない番号が書かれ、組の番号が入っていればその組に入って、
  置き場は変わらない。別のスレッドが 0 で入ると、別の番号になる。
- 入っている間の GetThreadPriority は "Pro Audio" が 15、"Audio" が 13。名前の大文字と小文字は分けない。前に置いた優先度 (-2・1・2・15) に
  よらない。
- 入っている間の SetThreadPriority は効き (GetThreadPriority がその値になる)、抜けると入る前の優先度に戻る。
- 入ったまま終わったスレッドの GetThreadPriority は、入る前の 0。
- 既に入っているスレッドは ERROR_THREAD_ALREADY_IN_TASK (1552)、登録の無い名前と空の名前は ERROR_INVALID_TASK_NAME (1550)、渡されていない番号
  0x7FFFFFFF は ERROR_INVALID_TASK_INDEX (1551) で NULL。番号の置き場は変わらない。
- 外す成功は最後のエラーを変えない。NULL は ERROR_INVALID_HANDLE で FALSE。
