/*
 * GetMonitorInfoW (user32)。体験版 9e38 が使う cbSize 40 の他に、MONITORINFOEXW の 104・A 版の 72・他の大きさ・画面でない値を
 * 渡し、答えと最後のエラー (前に 1234 にする) を書く。画面の大きさは機械で変わるので、矩形と旗は GetMonitorInfoA の書いた値と
 * 同じかだけを書く。装置名の欄は、書かれた単位と、書かれずに残った最初の位置を書く。
 */
#include "out.h"
#include "userw.h"

typedef void *HMONITOR;
IMPORT HMONITOR WINAPI MonitorFromWindow(HWND hwnd, DWORD flags);
IMPORT BOOL WINAPI GetMonitorInfoA(HMONITOR monitor, void *info);
IMPORT BOOL WINAPI GetMonitorInfoW(HMONITOR monitor, void *info);

#define MARK 1234u
#define FILL 0xEEEEEEEEu
#define WORDS 28

static void info(const char *name, HMONITOR monitor, DWORD size) {
    DWORD wide[WORDS];
    DWORD ansi[WORDS];
    const unsigned short *device = (const unsigned short *)(wide + 10);
    BOOL got;
    DWORD error;
    int same = 1;
    int i;
    for (i = 0; i < WORDS; i++) {
        wide[i] = FILL;
        ansi[i] = FILL;
    }
    wide[0] = size;
    ansi[0] = 40;
    GetMonitorInfoA(monitor, ansi);
    SetLastError(MARK);
    got = GetMonitorInfoW(monitor, wide);
    error = GetLastError();
    for (i = 1; i < 10; i++) {
        same = same && wide[i] == ansi[i];
    }
    put(name);
    put(" answer=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(error);
    put(" size=");
    put_hex(wide[0]);
    put(" same=");
    put_hex((DWORD)same);
    put(" written=");
    put_hex(wide[1] != FILL);
    put(" device=");
    for (i = 0; i < 36 && device[i] != 0xEEEEu; i++) {
        put_hex(device[i]);
        put(".");
    }
    put("\r\n");
}

void entry(void) {
    HMONITOR primary;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("monitorw: start\r\n");
    primary = MonitorFromWindow(NULL, 1);
    put("primary=");
    put_hex(primary != NULL);
    put("\r\n");
    info("info.40", primary, 40);
    info("info.104", primary, 104);
    info("info.72", primary, 72);
    info("info.0", primary, 0);
    info("info.44", primary, 44);
    info("info.105", primary, 105);
    info("info.null", NULL, 40);
    info("info.null.0", NULL, 0);
    put("monitorw: end\r\n");
    ExitProcess(42);
}
