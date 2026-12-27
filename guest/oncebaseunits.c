/*
 * プロセスで最初の user32 の関数が GetDialogBaseUnits のとき、その後の呼び出しの一度だけの準備 (最後のエラーを 0 にする) が
 * 残るかのゲスト (user32)。7-Zip の 7zFM は GetDialogBaseUnits の次に SystemParametersInfoW(SPI_GETWORKAREA) を呼ぶ。
 *
 * 各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"

IMPORT long WINAPI GetDialogBaseUnits(void);
IMPORT BOOL WINAPI SystemParametersInfoW(unsigned action, unsigned param, void *out, unsigned flags);
IMPORT int WINAPI GetSystemMetrics(int index);

#define MARK 1234u
#define SPI_GETWORKAREA 0x30u
#define SPI_GETNONCLIENTMETRICS 0x29u
#define SM_MIDEASTENABLED 0x4A
#define SM_CXSIZE 0x1E

static DWORD metrics[126];
static long work[4];

static void after(const char *name, DWORD value) {
    DWORD error = GetLastError();
    line(name, value);
    line("error", error);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    SetLastError(MARK);
    after("units", (DWORD)GetDialogBaseUnits());
    SetLastError(MARK);
    after("work", (DWORD)SystemParametersInfoW(SPI_GETWORKAREA, 0, work, 0));
    SetLastError(MARK);
    after("metric", (DWORD)GetSystemMetrics(SM_MIDEASTENABLED));
    metrics[0] = sizeof metrics;
    SetLastError(MARK);
    after("nonclient", (DWORD)SystemParametersInfoW(SPI_GETNONCLIENTMETRICS, sizeof metrics, metrics, 0));
    SetLastError(MARK);
    after("size", (DWORD)GetSystemMetrics(SM_CXSIZE));
    put("oncebaseunits: exit\r\n");
    ExitProcess(42);
}
