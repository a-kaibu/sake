/*
 * SystemParametersInfoA と GetSystemMetrics の、プロセスで一度だけ最後のエラーを 0 にする準備を共にするかの縦断シナリオ (user32)。
 * guest/spi.c は吉里吉里2 と同じ前置き (GetSystemMetrics を含む) の後の最初の SystemParametersInfoA が 0 にしないことを、
 * guest/metricfirst.c は SM_CXSIZE の最初の呼び出しが 0 にすることを測った。ここでは逆の順に呼ぶ:
 *
 * guest/spifirst.c と同じ順で、プロセスで最初の user32 の関数を SystemParametersInfoA(SPI_GETWORKAREA) にする (古い体験版は起動で
 * 最初に作業の領域を読む):
 * - プロセスで最初の user32 の関数として SystemParametersInfoA(SPI_GETWORKAREA) (`spi.`)、次に GetSystemMetrics(0x4A) (`metric.`)。
 * - 最初の SPI_GETNONCLIENTMETRICS (`nonclient.`)、次に最初の SM_CXSIZE (`size.`)。
 *
 * 各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"

IMPORT BOOL WINAPI SystemParametersInfoA(unsigned action, unsigned param, void *out, unsigned flags);
IMPORT int WINAPI GetSystemMetrics(int index);

#define MARK 1234u

static DWORD metrics[86];

void entry(void) {
    DWORD area[4] = {0, 0, 0, 0};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    SetLastError(MARK);
    line("spi", (DWORD)SystemParametersInfoA(0x30, 0, area, 0));
    line("spi.error", GetLastError());
    SetLastError(MARK);
    line("metric", (DWORD)GetSystemMetrics(0x4A));
    line("metric.error", GetLastError());
    metrics[0] = sizeof metrics;
    SetLastError(MARK);
    line("nonclient", (DWORD)SystemParametersInfoA(0x29, sizeof metrics, metrics, 0));
    line("nonclient.error", GetLastError());
    SetLastError(MARK);
    line("size", (DWORD)GetSystemMetrics(0x1E));
    line("size.error", GetLastError());
    put("spiwork: exit\r\n");
    ExitProcess(42);
}
