/*
 * ウィンドウの木の問い合わせ (user32 の GetAncestor・IsChild・GetTopWindow・GetLastActivePopup・IsHungAppWindow・EnumChildWindows・
 * EnumThreadWindows) の答えと最後のエラー。木は guest/wintree.h。
 *
 * - ancestor: 全てのウィンドウの GA_PARENT・GA_ROOT・GA_ROOTOWNER と、範囲の外の番号。
 * - child: 全ての組の IsChild。
 * - top: 全てのウィンドウの GetTopWindow。
 * - popup: 全てのウィンドウの GetLastActivePopup。
 * - children・thread: 呼び返しに来る順、途中で止めたとき、呼び返しが次に来るはずの子を壊したとき、無いウィンドウと無いスレッド。
 */
#include "wintree.h"

typedef BOOL(CALLBACK *WNDENUMPROC)(HWND, LPARAM);

IMPORT HWND WINAPI GetAncestor(HWND hwnd, UINT flags);
IMPORT BOOL WINAPI IsChild(HWND parent, HWND hwnd);
IMPORT HWND WINAPI GetTopWindow(HWND hwnd);
IMPORT HWND WINAPI GetLastActivePopup(HWND hwnd);
IMPORT BOOL WINAPI IsHungAppWindow(HWND hwnd);
IMPORT int WINAPI GetClassNameA(HWND hwnd, char *text, int size);
IMPORT HWND WINAPI GetDesktopWindow(void);
IMPORT BOOL WINAPI EnumChildWindows(HWND parent, WNDENUMPROC proc, LPARAM data);
IMPORT BOOL WINAPI EnumThreadWindows(DWORD thread, WNDENUMPROC proc, LPARAM data);

static int stop_after;
static int calls;
static HWND victim;

static void answer(const char *name, const char *of, const char *got) {
    DWORD error = GetLastError();
    put(name);
    put(" ");
    put(of);
    put("=");
    put(got);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static const char *place(HWND hwnd) {
    return hwnd == GetDesktopWindow() ? "desktop" : named(hwnd);
}

static void ancestors(HWND hwnd, const char *of) {
    static const char *const labels[5] = {"ancestor.zero", "ancestor.parent", "ancestor.root", "ancestor.rootowner", "ancestor.four"};
    UINT flags;
    for (flags = 0; flags < 5; flags++) {
        HWND got;
        DWORD error;
        SetLastError(MARK);
        got = GetAncestor(hwnd, flags);
        error = GetLastError();
        put(labels[flags]);
        put(" ");
        put(of);
        put("=");
        put(place(got));
        put(" error=");
        put_hex(error);
        put("\r\n");
    }
}

static BOOL CALLBACK visit(HWND hwnd, LPARAM data) {
    char kind[64];
    put("  visit ");
    put(named(hwnd));
    if (named(hwnd)[0] == 'o') {
        GetClassNameA(hwnd, kind, 64);
        put(" class=");
        put(kind);
    }
    put(" data=");
    put_hex((DWORD)data);
    put("\r\n");
    calls++;
    SetLastError(0x77);
    if (victim != NULL) {
        DestroyWindow(victim);
        victim = NULL;
    }
    return calls != stop_after;
}

static void walked(const char *name, const char *of, BOOL got) {
    answer(name, of, got == 1 ? "true" : got == 0 ? "false" : "odd");
}

static void children(const char *name, HWND parent, const char *of, int stop) {
    stop_after = stop;
    calls = 0;
    SetLastError(MARK);
    walked(name, of, EnumChildWindows(parent, visit, 0x55));
}

static void threads(const char *name, DWORD thread, int stop) {
    stop_after = stop;
    calls = 0;
    SetLastError(MARK);
    walked(name, "windows", EnumThreadWindows(thread, visit, 0x66));
}

void entry(void) {
    int i;
    int j;
    plant();
    put("wintree: start\r\n");
    for (i = 0; i < COUNT; i++) {
        ancestors(tree[i], names[i]);
    }
    ancestors(NULL, "null");
    ancestors(GetDesktopWindow(), "desktop");
    for (i = 0; i < COUNT; i++) {
        put("child ");
        put(names[i]);
        put("=");
        for (j = 0; j < COUNT; j++) {
            DWORD error;
            BOOL got;
            SetLastError(MARK);
            got = IsChild(tree[i], tree[j]);
            error = GetLastError();
            put(j == 0 ? "" : " ");
            put_hex((DWORD)got);
            put(":");
            put_hex(error);
        }
        put("\r\n");
    }
    SetLastError(MARK);
    walked("child.null", "top", IsChild(NULL, tree[TOP]));
    SetLastError(MARK);
    walked("child.of", "null", IsChild(tree[TOP], NULL));
    SetLastError(MARK);
    walked("child.desktop", "top", IsChild(GetDesktopWindow(), tree[TOP]));
    SetLastError(MARK);
    walked("child.desktop", "left", IsChild(GetDesktopWindow(), tree[LEFT]));
    for (i = 0; i < COUNT; i++) {
        HWND got;
        SetLastError(MARK);
        got = GetTopWindow(tree[i]);
        answer("top", names[i], named(got));
        SetLastError(MARK);
        got = GetLastActivePopup(tree[i]);
        answer("popup", names[i], named(got));
        SetLastError(MARK);
        walked("hung", names[i], IsHungAppWindow(tree[i]));
    }
    SetLastError(MARK);
    answer("popup", "null", named(GetLastActivePopup(NULL)));
    SetLastError(MARK);
    walked("hung", "null", IsHungAppWindow(NULL));
    for (i = 0; i < COUNT; i++) {
        children("children", tree[i], names[i], 0);
    }
    children("children.stop1", tree[TOP], "top", 1);
    children("children.stop3", tree[TOP], "top", 3);
    threads("thread.self", GetCurrentThreadId(), 0);
    threads("thread.stop2", GetCurrentThreadId(), 2);
    threads("thread.none", 3, 0);
    victim = tree[SECOND];
    children("children.killed", tree[TOP], "top", 0);
    victim = tree[POPUP];
    threads("thread.killed", GetCurrentThreadId(), 0);
    put("wintree: end\r\n");
    ExitProcess(42);
}
