/*
 * sake の msvcrt.dll: Windows の msvcrt.dll の関数を、ゲストの中で動く C で作る。互換層 (Rust) の
 * 関数の表ではなく、普通の DLL としてゲストのメモリに置き、kernel32 の関数だけを呼ぶ。
 *
 * どの関数も Windows 実機の msvcrt.dll と同じ結果になることを、guest/crt.golden の行で確かめる
 *
 * 部品 (guest/crt/msvcrt/ の .c) をここで一つの翻訳単位にまとめる。確保 (malloc など) は VirtualAlloc
 * で取った領域を自分で分ける。返すアドレスは 8 バイトの境に揃える (Windows の msvcrt と同じ)。
 * アドレスの値そのものは実機と違うが、ゲストへ見せる約束 (揃え、中身、NULL を返す場合) は同じ。
 */
#include "msvcrt/internal.h"

/* 浮動小数点数を使うオブジェクトが参照する印 (C のランタイムが置くもの)。 */
int _fltused = 0;

#include "msvcrt/lock.c"
#include "msvcrt/heap.c"
#include "msvcrt/memory.c"
#include "msvcrt/string.c"
#include "msvcrt/ctype.c"
#include "msvcrt/thread.c"
#include "msvcrt/number.c"
#include "msvcrt/sort.c"
#include "msvcrt/startup.c"
#include "msvcrt/env.c"
#include "msvcrt/lowio.c"
#include "msvcrt/openmode.c"
#include "msvcrt/buffer.c"
#include "msvcrt/stream.c"
#include "msvcrt/stdio.c"
#include "msvcrt/widestream.c"
#include "msvcrt/float.c"
#include "msvcrt/cvt.c"
#include "msvcrt/kinds.c"
#include "msvcrt/scan.c"
#include "msvcrt/convert.c"
#include "msvcrt/sscanf.c"
#include "msvcrt/output.c"
/* 飛び越しと SEH の枠 (jump.c・except.c) は x86 の FS の鎖の形。C++ の例外は x86 (cxx.c) と x64 (cxx64.c) で形が違う。 */
#ifdef _M_IX86
#include "msvcrt/jump.c"
#endif
#include "msvcrt/locale.c"
#include "msvcrt/signal.c"
#ifdef _M_IX86
#include "msvcrt/except.c"
#endif
#include "msvcrt/cxxshared.c"
#ifdef _M_IX86
#include "msvcrt/cxx.c"
#else
#include "msvcrt/cxx64.c"
#endif
#include "msvcrt/control.c"
#include "msvcrt/time.c"
#include "msvcrt/strftime.c"
#include "msvcrt/clock.c"
#include "msvcrt/bytes_moves.c"
#include "msvcrt/math.c"
#include "msvcrt/folder.c"
#include "msvcrt/files.c"
#include "msvcrt/tmpnam.c"
#include "msvcrt/process.c"
#include "msvcrt/mbctype.c"
#include "msvcrt/mbstring.c"
#include "msvcrt/mbstring2.c"
#include "msvcrt/mbchar.c"
#include "msvcrt/mbwide.c"
#include "msvcrt/mbwidth.c"
#include "msvcrt/path.c"
#include "msvcrt/multibyte.c"
#include "msvcrt/collate.c"
#include "msvcrt/nextafter.c"

/* ---- 初期化 -------------------------------------------------------------------------------- */

#define DLL_PROCESS_ATTACH 1
#define DLL_PROCESS_DETACH 0
#define DLL_THREAD_ATTACH 2
#define DLL_THREAD_DETACH 3

BOOL WINAPI DllMain(HANDLE instance, DWORD reason, LPVOID reserved) {
    (void)instance;
    (void)reserved;
    if (reason == DLL_PROCESS_ATTACH) {
        InitializeCriticalSection(&heap_lock);
        locks_start();
        mbctype_start();
        lowio_start();
        clock_start();
        return threads_start() && startup_start() && stdio_start() ? TRUE : FALSE;
    }
    if (reason == DLL_THREAD_ATTACH) {
        /* Windows の msvcrt と同じく、スレッドのデータを始まるときに作る。 */
        thread_data();
    } else if (reason == DLL_THREAD_DETACH) {
        thread_ends();
    } else if (reason == DLL_PROCESS_DETACH) {
        /* ExitProcess で終わるときも、流れの書きかけを書き出す。 */
        flush_all();
        threads_end();
        locks_end();
        DeleteCriticalSection(&heap_lock);
    }
    return TRUE;
}
