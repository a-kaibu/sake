/*
 * 処理されなかった SSE の例外 (#XM) の縦断シナリオ: 0 での割り算を隠さずに DIVSS を実行すると、ハンドラの
 * 無いプロセスは例外の番号 (STATUS_FLOAT_MULTIPLE_TRAPS) を終了コードにして終わる。
 */
#include "out.h"

int _fltused = 0;

void entry(void) {
    static const DWORD control = 0x1F80u & ~0x0200u;
    static const DWORD one = 0x3F800000u, zero = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("xmunhandled: start\r\n");
    __asm__ volatile("ldmxcsr %0\n\tmovss %1, %%xmm0\n\tdivss %2, %%xmm0" : : "m"(control), "m"(one), "m"(zero) : "xmm0", "memory");
    put("xmunhandled: not raised\r\n");
    ExitProcess(42);
}
