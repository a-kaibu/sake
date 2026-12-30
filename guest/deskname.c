/*
 * 画面の装置とデスクトップの名前の縦断シナリオ (user32 の EnumDisplayDevicesA・GetThreadDesktop・GetProcessWindowStation・
 * GetUserObjectInformationA・GetUserObjectInformationW、shcore の GetDpiForMonitor)。Unity 5.6 は画面の装置を EnumDisplayDevicesA で
 * 並べ、自分のデスクトップの名前が Default かを確かめ、ウィンドウの画面の DPI を引く。
 *
 * 装置の説明 (グラフィックボードの名前) は機械ごとに違うので書かず、名前と旗、書かれた欄だけを書く。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef struct {
    DWORD size;
    char name[32];
    char text[128];
    DWORD flags;
    char id[128];
    char key[128];
} DEVICE;

IMPORT BOOL WINAPI EnumDisplayDevicesA(LPCSTR device, DWORD index, DEVICE *found, DWORD flags);
IMPORT HANDLE WINAPI GetThreadDesktop(DWORD thread);
IMPORT HANDLE WINAPI GetProcessWindowStation(void);
IMPORT BOOL WINAPI GetUserObjectInformationA(HANDLE object, int index, void *data, DWORD length, DWORD *needed);
IMPORT BOOL WINAPI GetUserObjectInformationW(HANDLE object, int index, void *data, DWORD length, DWORD *needed);
IMPORT HANDLE WINAPI MonitorFromWindow(HANDLE window, DWORD flags);
IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);
typedef DWORD(WINAPI *DPI)(HANDLE monitor, int kind, DWORD *x, DWORD *y);

#define MARK 1234u
#define FILL 0x5A

static void device(const char *name, LPCSTR of, DWORD index, DWORD size, DWORD flags) {
    DEVICE found;
    DWORD i, error, result;
    unsigned char *bytes = (unsigned char *)&found;
    for (i = 0; i < sizeof found; i++) {
        bytes[i] = FILL;
    }
    found.size = size;
    SetLastError(MARK);
    result = (DWORD)EnumDisplayDevicesA(of, index, &found, flags);
    error = GetLastError();
    put(name);
    put(" result=");
    put_hex(result);
    put(" error=");
    put_hex(error);
    put(" size=");
    put_hex(found.size);
    if (result) {
        put(" name=");
        put(found.name);
        put(" flags=");
        put_hex(found.flags);
        put(" text=");
        put(found.text[0] ? "some" : "empty");
        put(" id=");
        put(found.id[0] == FILL ? "kept" : found.id[0] ? "some" : "empty");
        put(" key=");
        put(found.key[0] == FILL ? "kept" : found.key[0] ? "some" : "empty");
    } else {
        put(" name=");
        put(found.name[0] == FILL ? "kept" : found.name[0] ? "some" : "empty");
        put(" flags=");
        put(found.flags == 0x5A5A5A5Au ? "kept" : "written");
        for (result = 1, i = 4; i < sizeof found; i++) {
            result &= bytes[i] == 0;
        }
        put(result ? " zero" : " other");
    }
    put("\r\n");
}

static void object(const char *name, HANDLE handle, int index, DWORD length, DWORD with_data, DWORD wide, DWORD with_needed) {
    DWORD data[16], needed = 0xA5A5A5A5u, i, result;
    for (i = 0; i < 16; i++) {
        data[i] = 0xCCCCCCCCu;
    }
    SetLastError(MARK);
    result = (DWORD)(wide ? GetUserObjectInformationW : GetUserObjectInformationA)(handle, index, with_data ? data : NULL, length, with_needed ? &needed : NULL);
    put(name);
    put(" result=");
    put_hex(result);
    put(" error=");
    put_hex(GetLastError());
    put(" needed=");
    put_hex(needed);
    put(" data=");
    for (i = 0; i < 5; i++) {
        put_hex(data[i]);
        put(i == 4 ? "\r\n" : ",");
    }
}

void entry(void) {
    HANDLE desktop, station, event, module, monitor;
    DWORD x = 7, y = 7;
    DPI dpi;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("deskname: start\r\n");
    device("adapter.0", NULL, 0, sizeof(DEVICE), 0);
    device("monitor.0", "\\\\.\\DISPLAY1", 0, sizeof(DEVICE), 0);
    device("monitor.lower", "\\\\.\\display1", 0, sizeof(DEVICE), 0);
    device("monitor.100", "\\\\.\\DISPLAY1", 100, sizeof(DEVICE), 0);
    device("adapter.1000", NULL, 1000, sizeof(DEVICE), 0);
    device("adapter.name", "nothing", 0, sizeof(DEVICE), 0);
    SetLastError(MARK);
    desktop = GetThreadDesktop(GetCurrentThreadId());
    line("desktop.null", desktop == NULL);
    line("desktop.error", GetLastError());
    line("desktop.again", desktop == GetThreadDesktop(GetCurrentThreadId()));
    SetLastError(MARK);
    line("desktop.no_thread", (DWORD)GetThreadDesktop(0));
    line("desktop.no_thread.error", GetLastError());
    SetLastError(MARK);
    station = GetProcessWindowStation();
    line("station.null", station == NULL);
    line("station.error", GetLastError());
    line("station.again", station == GetProcessWindowStation());
    line("station.desktop", station == desktop);
    object("desktop.a.size", desktop, 2, 0, 0, 0, 1);
    object("desktop.a", desktop, 2, 16, 1, 0, 1);
    object("desktop.a.exact", desktop, 2, 8, 1, 0, 1);
    object("desktop.a.small", desktop, 2, 7, 1, 0, 1);
    object("desktop.a.no_needed", desktop, 2, 16, 1, 0, 0);
    object("desktop.a.type", desktop, 3, 16, 1, 0, 1);
    object("desktop.w.size", desktop, 2, 0, 0, 1, 1);
    object("desktop.w", desktop, 2, 20, 1, 1, 1);
    object("desktop.w.exact", desktop, 2, 16, 1, 1, 1);
    object("desktop.w.small", desktop, 2, 15, 1, 1, 1);
    object("desktop.w.type", desktop, 3, 20, 1, 1, 1);
    object("station.a.size", station, 2, 0, 0, 0, 1);
    object("station.a", station, 2, 16, 1, 0, 1);
    object("station.w.size", station, 2, 0, 0, 1, 1);
    object("station.w", station, 2, 20, 1, 1, 1);
    object("station.w.type", station, 3, 64, 1, 1, 1);
    object("null", NULL, 2, 16, 1, 0, 1);
    object("null.size", NULL, 2, 0, 0, 0, 1);
    event = CreateEventA(NULL, TRUE, FALSE, NULL);
    object("event", event, 2, 16, 1, 0, 1);
    monitor = MonitorFromWindow(NULL, 1);
    line("monitor.null", monitor == NULL);
    module = LoadLibraryA("shcore.dll");
    line("shcore.null", module == NULL);
    dpi = (DPI)GetProcAddress(module, "GetDpiForMonitor");
    line("dpi.null", dpi == NULL);
    SetLastError(MARK);
    line("dpi.effective", dpi(monitor, 0, &x, &y));
    line("dpi.error", GetLastError());
    line("dpi.x", x);
    line("dpi.y", y);
    x = y = 7;
    SetLastError(MARK);
    line("dpi.bad", dpi(NULL, 0, &x, &y));
    line("dpi.bad.error", GetLastError());
    line("dpi.bad.x", x);
    line("dpi.bad.y", y);
    put("deskname: exit\r\n");
    ExitProcess(42);
}
