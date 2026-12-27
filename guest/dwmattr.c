/*
 * dwmapi の DwmSetWindowAttribute。属性の番号、値の大きさ、値の番地、ウィンドウの種類ごとの結果と最後のエラーを出す。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT long WINAPI DwmSetWindowAttribute(HANDLE window, DWORD attribute, const void *value, DWORD size);
IMPORT HANDLE WINAPI CreateWindowExA(DWORD ex, LPCSTR class_name, LPCSTR name, DWORD style, int x, int y, int cx, int cy, HANDLE parent, HANDLE menu, HANDLE instance, void *param);
IMPORT BOOL WINAPI DestroyWindow(HANDLE window);
IMPORT HANDLE WINAPI GetDesktopWindow(void);
IMPORT __INTPTR_TYPE__ WINAPI DefWindowProcA(HANDLE window, unsigned int message, __UINTPTR_TYPE__ w, __INTPTR_TYPE__ l);

typedef struct {
    unsigned int style;
    void *proc;
    int class_extra;
    int window_extra;
    HANDLE instance;
    HANDLE icon;
    HANDLE cursor;
    HANDLE background;
    const char *menu_name;
    const char *class_name;
} CLASS_A;

IMPORT unsigned short WINAPI RegisterClassA(const CLASS_A *wc);

#define MARK 1234u
#define WS_CHILD_STYLE 0x40000000u

static void set(const char *name, HANDLE window, DWORD attribute, const void *value, DWORD size) {
    SetLastError(MARK);
    long result = DwmSetWindowAttribute(window, attribute, value, size);
    DWORD error = GetLastError();
    put(name);
    put("\r\n");
    line(" attribute", attribute);
    line(" size", size);
    line(" result", (DWORD)result);
    line(" error", error);
}

void entry(void) {
    static const DWORD zero[4] = {0, 0, 0, 0};
    static const DWORD sizes[] = {0, 1, 2, 3, 8, 16};
    static const DWORD values[] = {1, 2, 3, 4, 5, 100};
    static const DWORD enumerated[] = {2, 20, 33, 38};
    static CLASS_A wc;
    HANDLE window, child;
    DWORD attribute, i, j;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dwmattr: start\r\n");
    wc.proc = (void *)DefWindowProcA;
    wc.class_name = "dwmattr";
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "dwmattr", "attr", 0, 0, 0, 200, 100, NULL, NULL, NULL, NULL);
    child = CreateWindowExA(0, "dwmattr", "child", WS_CHILD_STYLE, 0, 0, 10, 10, window, NULL, NULL, NULL);
    for (attribute = 0; attribute <= 40; attribute++) {
        set("own", window, attribute, zero, 4);
    }
    for (i = 0; i < sizeof sizes / sizeof sizes[0]; i++) {
        set("own.size", window, 20, zero, sizes[i]);
    }
    set("own.null", window, 20, NULL, 4);
    set("own.null.empty", window, 20, NULL, 0);
    for (i = 0; i < sizeof enumerated / sizeof enumerated[0]; i++) {
        for (j = 0; j < sizeof values / sizeof values[0]; j++) {
            set("own.value", window, enumerated[i], &values[j], 4);
        }
    }
    for (attribute = 0; attribute <= 40; attribute++) {
        set("child", child, attribute, zero, 4);
    }
    for (attribute = 0; attribute <= 40; attribute++) {
        set("bogus.each", (HANDLE)0x12345678, attribute, zero, 4);
    }
    set("child.value", child, 33, &values[5], 4);
    set("child.size", child, 20, zero, 1);
    set("bogus.size", (HANDLE)0x12345678, 20, zero, 1);
    set("bogus.null", (HANDLE)0x12345678, 20, NULL, 4);
    set("desktop", GetDesktopWindow(), 20, zero, 4);
    set("null", NULL, 20, zero, 4);
    set("bogus", (HANDLE)0x12345678, 20, zero, 4);
    set("bogus.unknown", (HANDLE)0x12345678, 40, NULL, 0);
    DestroyWindow(window);
    set("destroyed", window, 20, zero, 4);
    put("dwmattr: end\r\n");
    ExitProcess(42);
}
