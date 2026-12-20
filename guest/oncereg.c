/*
 * プロセスで最初の GetSystemMetrics の準備と最初の SPI_GETNONCLIENTMETRICS の準備 (どちらも最後のエラーを 0 にする) を、
 * RegisterWindowMessageA が済ませないかの縦断シナリオ (user32)。古い体験版は起動でメッセージを登録してから画面の大きさと
 * NONCLIENTMETRICS を読む。
 *
 * 最後のエラーを 1234 にして RegisterWindowMessageA を呼び (答えが 0xC000 以上か)、次に GetSystemMetrics(SM_CXSCREEN)
 * (最初の呼び出しの準備がまだなら最後のエラーが 0 になる)、SystemParametersInfoA(SPI_GETNONCLIENTMETRICS) (最初の準備が
 * まだなら 0 になる) の後の最後のエラーを書く。
 */
#include "out.h"

IMPORT unsigned WINAPI RegisterWindowMessageA(const char *name);
IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT BOOL WINAPI SystemParametersInfoA(unsigned action, unsigned param, void *out, unsigned flags);

#define MARK 1234u

static DWORD metrics[86];

static void row(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("oncereg: start\r\n");
    SetLastError(MARK);
    row("register", (DWORD)(RegisterWindowMessageA("SakeOnceReg") >= 0xC000u));
    SetLastError(MARK);
    row("screen", (DWORD)(GetSystemMetrics(0) > 0));
    metrics[0] = sizeof metrics;
    SetLastError(MARK);
    row("nonclient", (DWORD)SystemParametersInfoA(0x29, sizeof metrics, metrics, 0));
    put("oncereg: exit\r\n");
    ExitProcess(42);
}
