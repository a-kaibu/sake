/*
 * dwmapi の、枠と合成を読む関数と、枠に指定を置く関数。結果、最後のエラー、受け取り先に書かれた語を出す。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI DestroyWindow(HWND hwnd);
IMPORT HWND WINAPI GetDesktopWindow(void);
IMPORT long WINAPI DwmIsCompositionEnabled(BOOL *enabled);
IMPORT long WINAPI DwmGetWindowAttribute(HWND hwnd, DWORD attribute, void *value, DWORD size);
IMPORT long WINAPI DwmSetWindowAttribute(HWND hwnd, DWORD attribute, const void *value, DWORD size);
IMPORT long WINAPI DwmExtendFrameIntoClientArea(HWND hwnd, const int *margins);
IMPORT BOOL WINAPI DwmDefWindowProc(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam, LRESULT *result);
IMPORT long WINAPI DwmEnableBlurBehindWindow(HWND hwnd, const void *blur);
IMPORT long WINAPI DwmEnableComposition(UINT action);
IMPORT long WINAPI DwmFlush(void);
IMPORT long WINAPI DwmInvalidateIconicBitmaps(HWND hwnd);

#include "composed.h"

#define MARK 1234
#define STRAY ((HWND)(UINT_PTR)0x12345678u)

#define ASK(name, call)                   \
    do {                                  \
        DWORD result_, error_;            \
        SetLastError(MARK);               \
        result_ = (DWORD)(call);          \
        error_ = GetLastError();          \
        line(name, result_);              \
        line(" error", error_);           \
    } while (0)

static void get(const char *name, HWND hwnd, DWORD attribute, DWORD size) {
    DWORD value[5], i;
    for (i = 0; i < 5; i++) {
        value[i] = 0xCCCCCCCCu;
    }
    line(name, attribute);
    line(" size", size);
    ASK(" result", DwmGetWindowAttribute(hwnd, attribute, value, size));
    for (i = 0; i < 5; i++) {
        if (value[i] != 0xCCCCCCCCu) {
            line(" word", i);
            line(" value", value[i]);
        }
    }
}

static void rect(HWND hwnd) {
    RECT r = {0, 0, 0, 0};
    GetWindowRect(hwnd, &r);
    line(" left", (DWORD)r.left);
    line(" top", (DWORD)r.top);
    line(" right", (DWORD)r.right);
    line(" bottom", (DWORD)r.bottom);
}

static void all(const char *name, HWND hwnd) {
    DWORD attribute;
    put(name);
    put("\r\n");
    rect(hwnd);
    for (attribute = 0; attribute <= 40; attribute++) {
        get(" get", hwnd, attribute, 16);
    }
}

static void bounds(const char *name, HWND hwnd) {
    put(name);
    put("\r\n");
    rect(hwnd);
    get(" get", hwnd, 1, 4);
    get(" get", hwnd, 5, 16);
    get(" get", hwnd, 9, 16);
    get(" get", hwnd, 14, 4);
    get(" get", hwnd, 37, 4);
}

static HWND make(DWORD ex, DWORD style, HWND parent) {
    HWND hwnd = CreateWindowExA(ex, "dwmget", "dwmget", style, 100, 100, 320, 240, parent, NULL, GetModuleHandleA(NULL), NULL);
    return hwnd;
}

static void extend(const char *name, HWND hwnd, const int *margins) {
    ASK(name, DwmExtendFrameIntoClientArea(hwnd, margins));
}

static void defproc_at(HWND hwnd, UINT message, WPARAM wparam, int x, int y) {
    LRESULT result = 0x5A5A;
    line("defproc", message);
    line(" x", (DWORD)x);
    line(" y", (DWORD)y);
    ASK(" handled", DwmDefWindowProc(hwnd, message, wparam, (LPARAM)((DWORD)x | ((DWORD)y << 16)), &result));
    line(" lresult", (DWORD)result);
}

/* どのメッセージも、扱ったと答えるか、答えを書くか、最後のエラーを変えるかを数える。 */
static void sweep(const char *name, HWND hwnd) {
    DWORD message, handled = 0, written = 0, errors = 0;
    for (message = 0; message < 0x400; message++) {
        LRESULT result = 0x5A5A;
        SetLastError(MARK);
        handled += DwmDefWindowProc(hwnd, message, 0, 0x00780078, &result) != 0;
        errors += GetLastError() != MARK;
        written += result != 0x5A5A;
    }
    put(name);
    put("\r\n");
    line(" handled", handled);
    line(" written", written);
    line(" errors", errors);
}

static void defproc(HWND hwnd, UINT message) {
    defproc_at(hwnd, message, 0, 120, 120);
}

/* 枠を広げたウィンドウの、見出しのボタンの上と外。 */
static void buttons(HWND hwnd) {
    static const int points[][2] = {{400, 115}, {355, 115}, {310, 115}, {200, 115}, {120, 220}, {400, 101}, {500, 500}};
    DWORD i;
    for (i = 0; i < sizeof points / sizeof points[0]; i++) {
        defproc_at(hwnd, 0x0084, 0, points[i][0], points[i][1]);
    }
    defproc_at(hwnd, 0x00A0, 20, 400, 115);
    defproc_at(hwnd, 0x00A1, 20, 400, 115);
    defproc_at(hwnd, 0x00A2, 20, 400, 115);
    defproc_at(hwnd, 0x02A2, 0, 0, 0);
}

void entry(void) {
    static const DWORD sizes[] = {0, 1, 3, 4, 8, 12, 15, 16, 20};
    static const DWORD sized[] = {1, 5, 9, 14, 37};
    static const int none[4] = {0, 0, 0, 0}, some[4] = {1, 2, 30, 4}, sheet[4] = {-1, -1, -1, -1};
    static const UINT messages[] = {0x0000, 0x0084, 0x00A0, 0x00A1, 0x0200, 0x02A2};
    static const DWORD one = 1, two = 2, zero = 0;
    struct {
        DWORD flags;
        BOOL enable;
        void *region;
        BOOL transition;
    } blur = {1, 1, NULL, 0};
    WNDCLASSA wc = {0};
    BOOL enabled = 7;
    HWND window, popup, child;
    DWORD i, j;
    GetSystemMetrics(0);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dwmget: start\r\n");
    wc.proc = DefWindowProcA;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "dwmget";
    RegisterClassA(&wc);
    ASK("composition", DwmIsCompositionEnabled(&enabled));
    line(" enabled", (DWORD)enabled);
    ASK("composition.null", DwmIsCompositionEnabled(NULL));
    ASK("composition.null.next", DwmIsCompositionEnabled(NULL));

    window = make(0, 0x10CF0000u, NULL);
    composed(window);
    get("first", window, 1, 4);
    all("overlapped", window);
    get("zero.again", window, 0, 4);
    for (i = 0; i < sizeof sized / sizeof sized[0]; i++) {
        for (j = 0; j < sizeof sizes / sizeof sizes[0]; j++) {
            get("sized", window, sized[i], sizes[j]);
        }
        ASK("null", DwmGetWindowAttribute(window, sized[i], NULL, 16));
    }
    child = make(0, 0x50000000u, window);
    all("child", child);
    popup = make(0, 0x90000000u, NULL);
    bounds("popup", popup);
    DestroyWindow(popup);
    popup = make(0, 0x90C00000u, NULL);
    bounds("popup.caption", popup);
    DestroyWindow(popup);
    popup = make(0, 0x90040000u, NULL);
    bounds("popup.thick", popup);
    DestroyWindow(popup);
    popup = make(0, 0x90800000u, NULL);
    bounds("popup.border", popup);
    DestroyWindow(popup);
    popup = make(0, 0x90400000u, NULL);
    bounds("popup.dialogframe", popup);
    DestroyWindow(popup);
    popup = make(0x00000080u, 0x10CF0000u, NULL);
    composed(popup);
    bounds("tool", popup);
    DestroyWindow(popup);
    popup = make(0, 0x00CF0000u, NULL);
    bounds("hidden", popup);
    DestroyWindow(popup);
    popup = make(0, 0x10C80000u, NULL);
    composed(popup);
    bounds("fixed", popup);
    DestroyWindow(popup);
    bounds("desktop", GetDesktopWindow());
    bounds("stray", STRAY);
    bounds("null.window", NULL);
    bounds("destroyed", popup);

    ASK("set.dark", DwmSetWindowAttribute(window, 20, &one, 4));
    get("after", window, 20, 4);
    ASK("set.corner", DwmSetWindowAttribute(window, 33, &two, 4));
    get("after", window, 33, 4);
    ASK("set.cloak", DwmSetWindowAttribute(window, 13, &one, 4));
    get("after", window, 14, 4);
    get("after", child, 14, 4);
    ASK("set.uncloak", DwmSetWindowAttribute(window, 13, &zero, 4));
    get("after", window, 14, 4);
    ASK("set.policy", DwmSetWindowAttribute(window, 2, &one, 4));
    bounds("after.policy", window);
    ASK("set.policy.back", DwmSetWindowAttribute(window, 2, &zero, 4));
    bounds("after.policy.back", window);

    extend("extend.first", GetDesktopWindow(), some);
    extend("extend.none", window, none);
    extend("extend.some", window, some);
    sweep("sweep", window);
    extend("extend.sheet", window, sheet);
    sweep("sweep.sheet", window);
    buttons(window);
    extend("extend.none.again", window, none);
    buttons(window);
    extend("extend.none.third", window, none);
    ASK("composition.null.again", DwmIsCompositionEnabled(NULL));
    extend("extend.some.again", window, some);
    bounds("after.extend", window);
    /* 余白の NULL は Windows でアクセス違反になるので呼ばない。 */
    extend("extend.child", child, some);
    extend("extend.desktop", GetDesktopWindow(), some);
    extend("extend.stray", STRAY, some);
    extend("extend.window.null", NULL, some);

    for (i = 0; i < sizeof messages / sizeof messages[0]; i++) {
        defproc(window, messages[i]);
    }
    defproc(STRAY, 0x0084);
    defproc(NULL, 0x0084);

    ASK("blur", DwmEnableBlurBehindWindow(window, &blur));
    blur.enable = 0;
    ASK("blur.off", DwmEnableBlurBehindWindow(window, &blur));
    blur.flags = 0;
    ASK("blur.flags", DwmEnableBlurBehindWindow(window, &blur));
    blur.flags = 8;
    ASK("blur.flags.high", DwmEnableBlurBehindWindow(window, &blur));
    blur.flags = 1;
    for (i = 0; i < 20; i++) {
        blur.flags = i;
        line("blur.each", i);
        ASK(" result", DwmEnableBlurBehindWindow(window, &blur));
    }
    blur.flags = 1;
    ASK("blur.null", DwmEnableBlurBehindWindow(window, NULL));
    ASK("blur.child", DwmEnableBlurBehindWindow(child, &blur));
    ASK("blur.stray", DwmEnableBlurBehindWindow(STRAY, &blur));
    ASK("blur.window.null", DwmEnableBlurBehindWindow(NULL, &blur));

    ASK("enable.off", DwmEnableComposition(0));
    ASK("enable.on", DwmEnableComposition(1));
    ASK("enable.two", DwmEnableComposition(2));
    ASK("composition.after", DwmIsCompositionEnabled(&enabled));
    line(" enabled", (DWORD)enabled);
    ASK("flush", DwmFlush());
    ASK("invalidate", DwmInvalidateIconicBitmaps(window));
    ASK("invalidate.stray", DwmInvalidateIconicBitmaps(STRAY));
    ASK("invalidate.child", DwmInvalidateIconicBitmaps(child));
    put("dwmget: end\r\n");
    ExitProcess(42);
}
