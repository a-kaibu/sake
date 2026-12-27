/*
 * ChangeDisplaySettingsW・ExA・ExW (user32)。試し (CDS_TEST) の答えと最後のエラー、そして窓の無いプロセスでの全画面の切り替え。
 */
#include "out.h"

typedef unsigned short WCHAR16;

IMPORT LONG WINAPI ChangeDisplaySettingsA(void *devmode, DWORD flags);
IMPORT LONG WINAPI ChangeDisplaySettingsW(void *devmode, DWORD flags);
IMPORT LONG WINAPI ChangeDisplaySettingsExA(const char *device, void *devmode, void *hwnd, DWORD flags, void *param);
IMPORT LONG WINAPI ChangeDisplaySettingsExW(const WCHAR16 *device, void *devmode, void *hwnd, DWORD flags, void *param);
IMPORT int WINAPI GetSystemMetrics(int index);

#define MARK 1234u
#define NARROW 156u
#define WIDE 220u

static const WCHAR16 DISPLAY1[] = {'\\', '\\', '.', '\\', 'd', 'i', 's', 'p', 'l', 'a', 'y', '1', 0};
static const WCHAR16 MISSING[] = {'\\', '\\', '.', '\\', 'D', 'I', 'S', 'P', 'L', 'A', 'Y', '9', 0};

static DWORD asked[WIDE / 4];

/* size_at は dmSize の位置 (A は 36、W は 68)。 */
static void *ask(DWORD size_at, DWORD width, DWORD height, DWORD bits) {
    DWORD i;
    unsigned char *bytes = (unsigned char *)asked;
    DWORD shift = size_at == 36 ? 0 : 64;
    for (i = 0; i < WIDE / 4; i++) {
        asked[i] = 0;
    }
    bytes[size_at] = (unsigned char)(size_at == 36 ? NARROW : WIDE);
    *(DWORD *)(bytes + 40 + (size_at == 36 ? 0 : 32)) = bits == 0 ? 0x00180000u : 0x001C0000u;
    *(DWORD *)(bytes + 104 + shift) = bits;
    *(DWORD *)(bytes + 108 + shift) = width;
    *(DWORD *)(bytes + 112 + shift) = height;
    return asked;
}

static void answered(const char *name, LONG result) {
    DWORD error = GetLastError();
    line(name, (DWORD)result);
    line(" error", error);
}

#define CHANGE(name, call) \
    do { \
        SetLastError(MARK); \
        answered(name, (call)); \
    } while (0)

static void screen(void) {
    line(" width", (DWORD)GetSystemMetrics(0));
    line(" height", (DWORD)GetSystemMetrics(1));
}

void entry(void) {
    static const DWORD DEEP[4] = {8, 16, 24, 32};
    DWORD i;
    int ignored = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("chgex: start\r\n");
    screen();

    CHANGE("w.null", ChangeDisplaySettingsW(NULL, 0));
    CHANGE("w.test", ChangeDisplaySettingsW(ask(68, 800, 600, 0), 2));
    CHANGE("w.test.bad", ChangeDisplaySettingsW(ask(68, 801, 601, 0), 2));
    CHANGE("exa.null", ChangeDisplaySettingsExA(NULL, NULL, NULL, 0, NULL));
    CHANGE("exa.test", ChangeDisplaySettingsExA(NULL, ask(36, 800, 600, 0), NULL, 2, NULL));
    CHANGE("exa.test.bad", ChangeDisplaySettingsExA(NULL, ask(36, 801, 601, 0), NULL, 2, NULL));
    CHANGE("exa.named", ChangeDisplaySettingsExA("\\\\.\\DISPLAY1", ask(36, 800, 600, 0), NULL, 2, NULL));
    CHANGE("exa.missing", ChangeDisplaySettingsExA("\\\\.\\DISPLAY9", ask(36, 800, 600, 0), NULL, 2, NULL));
    CHANGE("exa.hwnd", ChangeDisplaySettingsExA(NULL, ask(36, 800, 600, 0), (void *)0x1234, 2, NULL));
    CHANGE("exa.param", ChangeDisplaySettingsExA(NULL, ask(36, 800, 600, 0), NULL, 2, &ignored));
    CHANGE("exw.null", ChangeDisplaySettingsExW(NULL, NULL, NULL, 0, NULL));
    CHANGE("exw.test", ChangeDisplaySettingsExW(NULL, ask(68, 800, 600, 0), NULL, 2, NULL));
    CHANGE("exw.test.bad", ChangeDisplaySettingsExW(NULL, ask(68, 801, 601, 0), NULL, 2, NULL));
    CHANGE("exw.named", ChangeDisplaySettingsExW(DISPLAY1, ask(68, 800, 600, 0), NULL, 2, NULL));
    CHANGE("exw.missing", ChangeDisplaySettingsExW(MISSING, ask(68, 800, 600, 0), NULL, 2, NULL));
    for (i = 0; i < 4; i++) {
        line("deep", DEEP[i]);
        CHANGE(" a", ChangeDisplaySettingsA(ask(36, 800, 600, DEEP[i]), 2));
        CHANGE(" w", ChangeDisplaySettingsW(ask(68, 800, 600, DEEP[i]), 2));
        CHANGE(" exa", ChangeDisplaySettingsExA(NULL, ask(36, 800, 600, DEEP[i]), NULL, 2, NULL));
        CHANGE(" exw", ChangeDisplaySettingsExW(NULL, ask(68, 800, 600, DEEP[i]), NULL, 2, NULL));
    }

    CHANGE("w.full", ChangeDisplaySettingsW(ask(68, 1280, 720, 0), 4));
    screen();
    CHANGE("w.back", ChangeDisplaySettingsW(NULL, 0));
    screen();
    CHANGE("exa.full", ChangeDisplaySettingsExA(NULL, ask(36, 1280, 720, 0), NULL, 4, NULL));
    screen();
    CHANGE("exa.back", ChangeDisplaySettingsExA(NULL, NULL, NULL, 0, NULL));
    screen();
    CHANGE("exw.full", ChangeDisplaySettingsExW(NULL, ask(68, 1280, 720, 0), NULL, 4, NULL));
    screen();
    CHANGE("exw.back", ChangeDisplaySettingsExW(NULL, NULL, NULL, 0, NULL));
    screen();
    put("chgex: end\r\n");
    ExitProcess(42);
}
