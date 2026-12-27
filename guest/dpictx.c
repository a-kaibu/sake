/*
 * DPI の意識の文脈 (DPI_AWARENESS_CONTEXT) の関数。manifest の無い実行ファイルで、疑似ハンドル (-1 から -5) と
 * 返る文脈の値・意識の段・DPI・等しさ・有効さ、スレッドとプロセスの切り替え、切り替えた後のウィンドウを書く。
 */
#include "out.h"
#include "user.h"
#include "dpiimports.h"

IMPORT HANDLE WINAPI GetCurrentProcess(void);

#define MARK 1234u

static void answer(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    line(" error", error);
    SetLastError(MARK);
}

static void describe(const char *name, HANDLE context) {
    put(name);
    put("\r\n");
    SetLastError(MARK);
    answer(" value", WORD_OF(context));
    answer(" valid", (DWORD)IsValidDpiAwarenessContext(context));
    answer(" awareness", (DWORD)GetAwarenessFromDpiAwarenessContext(context));
    answer(" dpi", GetDpiFromDpiAwarenessContext(context));
}

static HWND window(void) {
    static BOOL registered;
    if (!registered) {
        WNDCLASSA class = {0};
        class.proc = DefWindowProcA;
        class.class_name = "dpiprobe";
        registered = RegisterClassA(&class) != 0;
    }
    return CreateWindowExA(0, "dpiprobe", "w", 0x00CF0000u, 0, 0, 200, 100, NULL, NULL, NULL, NULL);
}

static void window_context(const char *name) {
    HWND made = window();
    put(name);
    put("\r\n");
    describe(" window.context", GetWindowDpiAwarenessContext(made));
    SetLastError(MARK);
    answer(" window.dpi", GetDpiForWindow(made));
    DestroyWindow(made);
}

static void state(void) {
    describe("thread", GetThreadDpiAwarenessContext());
    SetLastError(MARK);
    answer("process.aware", (DWORD)IsProcessDPIAware());
    answer("process.dpi", GetSystemDpiForProcess(GetCurrentProcess()));
    answer("system.dpi", GetDpiForSystem());
}

static void equality(void) {
    int a, b;
    HANDLE current = GetThreadDpiAwarenessContext();
    for (a = -5; a <= 0; a++) {
        put("equal");
        for (b = -5; b <= 0; b++) {
            put(AreDpiAwarenessContextsEqual(HANDLE_OF(a), HANDLE_OF(b)) ? " 1" : " 0");
        }
        put(AreDpiAwarenessContextsEqual(HANDLE_OF(a), current) ? " current=1\r\n" : " current=0\r\n");
    }
}

void entry(void) {
    int i;
    HANDLE kept;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dpictx: start\r\n");
    state();
    for (i = -6; i <= 1; i++) {
        line("pseudo", (DWORD)i);
        describe("", HANDLE_OF(i));
    }
    equality();
    window_context("before");
    SetLastError(MARK);
    describe("desktop", GetWindowDpiAwarenessContext(GetDesktopWindow()));
    SetLastError(MARK);
    describe("null", GetWindowDpiAwarenessContext(NULL));
    SetLastError(MARK);
    answer("nonclient.null", (DWORD)EnableNonClientDpiScaling(NULL));
    answer("nonclient", (DWORD)EnableNonClientDpiScaling(window()));
    answer("process.dpi.null", GetSystemDpiForProcess(NULL));
    for (i = -5; i <= 1; i++) {
        line("set.thread", (DWORD)i);
        SetLastError(MARK);
        kept = SetThreadDpiAwarenessContext(HANDLE_OF(i));
        answer(" previous", WORD_OF(kept));
        state();
        window_context("after");
        if (kept != NULL) {
            SetLastError(MARK);
            answer(" restore", WORD_OF(SetThreadDpiAwarenessContext(kept)));
        }
    }
    SetLastError(MARK);
    answer("set.process.zero", (DWORD)SetProcessDpiAwarenessContext(NULL));
    answer("set.process.bad", (DWORD)SetProcessDpiAwarenessContext(HANDLE_OF(7)));
    answer("set.process.v2", (DWORD)SetProcessDpiAwarenessContext(HANDLE_OF(-4)));
    state();
    window_context("process.v2");
    SetLastError(MARK);
    answer("set.process.again", (DWORD)SetProcessDpiAwarenessContext(HANDLE_OF(-2)));
    state();
    ExitProcess(42);
}
