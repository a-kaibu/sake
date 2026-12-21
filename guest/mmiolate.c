/*
 * winmm の時刻の関数を先に呼んだプロセスで最初の mmio の関数の最後のエラー。guest/mmiofirst.c は mmio の関数が winmm の最初の呼び出しのときを
 * 問う。体験版 (113f) は timeGetTime を呼んだ後で mmio を使う。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"
#include "winmm.h"

IMPORT DWORD WINAPI mmioStringToFOURCCA(LPCSTR text, UINT flags);
IMPORT DWORD WINAPI timeGetTime(void);

#define MARK 1234u
#define MMIO_TOUPPER 0x10u

static void fourcc(const char *name, const char *text, UINT flags) {
    DWORD code;
    DWORD error;
    SetLastError(MARK);
    code = mmioStringToFOURCCA(text, flags);
    error = GetLastError();
    put(name);
    put("=");
    put_hex(code);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("mmiolate: start\r\n");
    SetLastError(MARK);
    timeGetTime();
    line("time.error", GetLastError());
    SetLastError(MARK);
    line("time.positive", timeGetTime() != 0);
    line("time.again.error", GetLastError());
    fourcc("plain", "fmt ", 0);
    fourcc("plain.again", "fmt ", 0);
    fourcc("upper", "RIFF", MMIO_TOUPPER);
    fourcc("upper.again", "wave", MMIO_TOUPPER);
    put("mmiolate: end\r\n");
    ExitProcess(42);
}
