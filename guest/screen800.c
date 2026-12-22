/*
 * 画面の大きさを 800x600 に替えた後の、画面の大きさに付いて動く値の縦断シナリオ (user32 の ChangeDisplaySettingsA)。体験版
 * 4025deebff58 は始めに 800x600 の全画面にする。値と順は guest/screenhd.c (1280x720) と同じ。
 *
 * ウィンドウは作らない。画面の大きさを替えるので CI の Windows の仮想機だけで動かす (人の使う PC では動かさない)。
 */
#include "out.h"
#include "user.h"
#include "paint.h"

IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT BOOL WINAPI SystemParametersInfoA(UINT action, UINT param, void *value, UINT flags);
IMPORT HANDLE WINAPI MonitorFromPoint(POINT point, DWORD flags);
IMPORT BOOL WINAPI GetMonitorInfoA(HANDLE monitor, void *info);
IMPORT int WINAPI GetDeviceCaps(HDC dc, int index);
IMPORT HWND WINAPI GetDesktopWindow(void);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI EnumDisplaySettingsA(LPCSTR device, DWORD index, void *mode);
IMPORT LONG WINAPI ChangeDisplaySettingsA(void *mode, DWORD flags);
IMPORT BOOL WINAPI GetCursorPos(POINT *point);

#define MARK 1234u
#define CDS_FULLSCREEN 4u
#define SPI_GETWORKAREA 0x30u
#define METRICS 0x60
#define VARIES 0x5D
#define CAPS 0x80
#define OTHERS 21

typedef struct {
    DWORD metrics[METRICS];
    DWORD caps[CAPS];
    DWORD others[OTHERS];
} VALUES;

static VALUES first;
static VALUES now;

static void collect(VALUES *values) {
    unsigned char mode[0x9C];
    POINT origin;
    HDC dc;
    DWORD *others = values->others;
    int i;
    for (i = 0; i < METRICS; i++) {
        values->metrics[i] = i == VARIES ? 0u : (DWORD)GetSystemMetrics(i);
    }
    dc = GetDC(NULL);
    for (i = 0; i < CAPS; i++) {
        values->caps[i] = (DWORD)GetDeviceCaps(dc, i);
    }
    ReleaseDC(NULL, dc);
    SystemParametersInfoA(SPI_GETWORKAREA, 0, others, 0);
    others[4] = 40;
    origin.x = 0;
    origin.y = 0;
    GetMonitorInfoA(MonitorFromPoint(origin, 0), others + 4);
    GetWindowRect(GetDesktopWindow(), (RECT *)(others + 14));
    for (i = 0; i < (int)sizeof mode; i++) {
        mode[i] = 0;
    }
    *(unsigned short *)(mode + 36) = sizeof mode;
    EnumDisplaySettingsA(NULL, 0xFFFFFFFFu, mode);
    others[18] = *(DWORD *)(mode + 104);
    others[19] = *(DWORD *)(mode + 108);
    others[20] = *(DWORD *)(mode + 112);
}

static void table(const char *name, const DWORD *values, int count) {
    int i;
    for (i = 0; i < count; i++) {
        put("small.");
        put(name);
        put(".");
        put_hex((DWORD)i);
        put("=");
        put_hex(values[i]);
        put("\r\n");
    }
}

static BOOL same(void) {
    const DWORD *a = (const DWORD *)&first;
    const DWORD *b = (const DWORD *)&now;
    unsigned int i;
    for (i = 0; i < sizeof first / sizeof(DWORD); i++) {
        if (a[i] != b[i]) {
            return FALSE;
        }
    }
    return TRUE;
}

static void result(const char *name, LONG value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex((DWORD)value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void change(const char *name, DWORD width, DWORD height) {
    unsigned char mode[0x9C];
    unsigned int i;
    for (i = 0; i < sizeof mode; i++) {
        mode[i] = 0;
    }
    *(unsigned short *)(mode + 36) = sizeof mode;
    *(DWORD *)(mode + 40) = 0x00180000u;
    *(DWORD *)(mode + 108) = width;
    *(DWORD *)(mode + 112) = height;
    SetLastError(MARK);
    result(name, ChangeDisplaySettingsA(mode, CDS_FULLSCREEN));
}

static void restore(const char *name) {
    SetLastError(MARK);
    result(name, ChangeDisplaySettingsA(NULL, 0));
}

void entry(void) {
    POINT cursor;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("screen800: start\r\n");
    collect(&first);
    change("same", first.metrics[0], first.metrics[1]);
    change("missing", 1024, 576);
    change("small", 800, 600);
    collect(&now);
    GetCursorPos(&cursor);
    table("metric", now.metrics, METRICS);
    table("caps", now.caps, CAPS);
    table("other", now.others, OTHERS);
    line("small.cursor.x", (DWORD)cursor.x);
    line("small.cursor.y", (DWORD)cursor.y);
    change("again", 800, 600);
    restore("restore");
    collect(&now);
    line("back.same", (DWORD)same());
    GetCursorPos(&cursor);
    line("back.cursor.x", (DWORD)cursor.x);
    line("back.cursor.y", (DWORD)cursor.y);
    restore("restore.again");
    put("screen800: end\r\n");
    ExitProcess(42);
}
