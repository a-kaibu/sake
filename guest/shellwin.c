/*
 * 外の様子を尋ねる user32 の関数: GetShellWindow、GetPointerDevices、GetPointerInfo。シェルのウィンドウは無いか有るか、有れば
 * クラスの名前と、自分のプロセスのものかを書く (ハンドルの番号は書かない)。機器の数は実機ごとに違うので、数の問い合わせと、
 * 数 0 の入れ物・NULL の数の番地の答えだけを書く。
 */
#include "out.h"
#include "user.h"

IMPORT HWND WINAPI GetShellWindow(void);
IMPORT BOOL WINAPI GetPointerDevices(UINT *count, void *devices);
IMPORT BOOL WINAPI GetPointerInfo(UINT pointer, void *info);
IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT int WINAPI GetClassNameA(HWND window, char *name, int size);
IMPORT DWORD WINAPI GetWindowThreadProcessId(HWND window, DWORD *process);
IMPORT DWORD WINAPI GetCurrentProcessId(void);
IMPORT HWND WINAPI FindWindowA(const char *klass, const char *title);
IMPORT BOOL WINAPI IsWindowVisible(HWND window);

#define MARK 1234u

static DWORD room[512];

static void word(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void answered(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    word(" returned", value);
    word(" error", error);
    put("\r\n");
}

static void shell(void) {
    char name[64];
    HWND window;
    DWORD process = 0;
    SetLastError(MARK);
    window = GetShellWindow();
    answered("shell", window != NULL);
    if (window) {
        SetLastError(MARK);
        answered("  iswindow", (DWORD)IsWindow(window));
        name[0] = 0;
        GetClassNameA(window, name, sizeof name);
        put("  class=");
        put(name);
        put("\r\n");
        GetWindowThreadProcessId(window, &process);
        word("  own_process", process == GetCurrentProcessId());
        put("\r\n");
        SetLastError(MARK);
        answered("  visible", (DWORD)IsWindowVisible(window));
        SetLastError(MARK);
        answered("  found_by_class", FindWindowA("Progman", NULL) == window);
        SetLastError(MARK);
        answered("  found_by_class_lower", FindWindowA("progman", NULL) == window);
        SetLastError(MARK);
        answered("  found_by_title", FindWindowA(NULL, "Program Manager") == window);
        SetLastError(MARK);
        answered("  found_by_both", FindWindowA("Progman", "Program Manager") == window);
        SetLastError(MARK);
        answered("  again", GetShellWindow() == window);
    }
}

static void pointers(void) {
    UINT count = MARK;
    UINT ids[] = {0, 1, 2, 0x10000};
    int i, k, written;
    SetLastError(MARK);
    answered("devices_count", (DWORD)GetPointerDevices(&count, NULL));
    word("  digitizers", (DWORD)GetSystemMetrics(94));
    word(" count_nonzero", count != 0);
    put("\r\n");
    if (count == 0) {
        for (i = 0; i < 512; i++) {
            room[i] = 0xCCCCCCCCu;
        }
        SetLastError(MARK);
        answered("devices_room", (DWORD)GetPointerDevices(&count, room));
        word("  count", count);
        word(" first", room[0]);
        put("\r\n");
    }
    count = 10;
    for (i = 0; i < 512; i++) {
        room[i] = 0xCCCCCCCCu;
    }
    SetLastError(MARK);
    answered("devices_ten", (DWORD)GetPointerDevices(&count, room));
    word("  count", count);
    word(" first", room[0]);
    put("\r\n");
    count = 10;
    SetLastError(MARK);
    answered("devices_ten_query", (DWORD)GetPointerDevices(&count, NULL));
    word("  count", count);
    put("\r\n");
    SetLastError(MARK);
    answered("devices_null_count", (DWORD)GetPointerDevices(NULL, NULL));
    SetLastError(MARK);
    answered("devices_null_count_room", (DWORD)GetPointerDevices(NULL, room));
    for (k = 0; k < 4; k++) {
        for (i = 0; i < 512; i++) {
            room[i] = 0xCCCCCCCCu;
        }
        SetLastError(MARK);
        answered("info", (DWORD)GetPointerInfo(ids[k], room));
        written = 0;
        for (i = 0; i < 512; i++) {
            written += room[i] != 0xCCCCCCCCu;
        }
        word("  id", ids[k]);
        word(" written", (DWORD)written);
        put("\r\n");
    }
    SetLastError(MARK);
    answered("info_null", (DWORD)GetPointerInfo(1, NULL));
}

void entry(void) {
    out = GetStdHandle((DWORD)-11);
    GetSystemMetrics(0);
    shell();
    pointers();
    ExitProcess(42);
}
