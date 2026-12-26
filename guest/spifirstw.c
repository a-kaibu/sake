/*
 * guest/spifirst.c の呼び方を W 版の SystemParametersInfoW にしたゲスト (NONCLIENTMETRICSW は 504 バイト)。
 */
#include "out.h"

IMPORT BOOL WINAPI SystemParametersInfoW(unsigned action, unsigned param, void *out, unsigned flags);
IMPORT int WINAPI GetSystemMetrics(int index);

#define MARK 1234u

static DWORD metrics[126];

void entry(void) {
    DWORD lines = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    SetLastError(MARK);
    line("spi", (DWORD)SystemParametersInfoW(0x68, 0, &lines, 0));
    line("spi.error", GetLastError());
    SetLastError(MARK);
    line("metric", (DWORD)GetSystemMetrics(0x4A));
    line("metric.error", GetLastError());
    metrics[0] = sizeof metrics;
    SetLastError(MARK);
    line("nonclient", (DWORD)SystemParametersInfoW(0x29, sizeof metrics, metrics, 0));
    line("nonclient.error", GetLastError());
    SetLastError(MARK);
    line("size", (DWORD)GetSystemMetrics(0x1E));
    line("size.error", GetLastError());
    put("spifirstw: exit\r\n");
    ExitProcess(42);
}
