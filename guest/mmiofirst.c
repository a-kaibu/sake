/*
 * プロセスで最初の winmm の mmioStringToFOURCCA の最後のエラー。guest/mmiomem.c は体験版の順 (mmioOpenA と mmioDescend の後の、大文字にする
 * 呼び出しが最初) で問う。ここでは大文字にしない呼び出し、空の文字列を大文字にする呼び出し、文字のある文字列を大文字にする呼び出しの順に問い、
 * どれが最初の準備 (最後のエラーを変える) をするかを確かめる。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"
#include "winmm.h"

IMPORT DWORD WINAPI mmioStringToFOURCCA(LPCSTR text, UINT flags);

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
    put("mmiofirst: start\r\n");
    fourcc("plain", "fmt ", 0);
    fourcc("empty.upper", "", MMIO_TOUPPER);
    fourcc("upper", "RIFF", MMIO_TOUPPER);
    fourcc("upper.again", "wave", MMIO_TOUPPER);
    fourcc("digits.upper", "12 _", MMIO_TOUPPER);
    put("mmiofirst: end\r\n");
    ExitProcess(42);
}
