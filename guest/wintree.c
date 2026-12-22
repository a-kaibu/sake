/*
 * ウィンドウの木の問い合わせ (user32 の GetAncestor・IsChild・GetTopWindow・GetLastActivePopup・IsHungAppWindow・EnumChildWindows・
 * EnumWindows) の答えと最後のエラー。木は guest/wintree.h。
 *
 * - ancestor: 全てのウィンドウの GA_PARENT・GA_ROOT・GA_ROOTOWNER と、範囲の外の番号。
 * - child: 全ての組の IsChild。
 * - top: 全てのウィンドウの GetTopWindow。
 * - popup: 全てのウィンドウの GetLastActivePopup。
 * - children・windows: 呼び返しに来る順、途中で止めたとき、呼び返しが次に来るはずのウィンドウを壊したとき、無いウィンドウ。
 */
#include "wintree.h"

typedef BOOL(CALLBACK *WNDENUMPROC)(HWND, LPARAM);

IMPORT HWND WINAPI GetAncestor(HWND hwnd, UINT flags);
IMPORT BOOL WINAPI IsChild(HWND parent, HWND hwnd);
IMPORT HWND WINAPI GetTopWindow(HWND hwnd);
IMPORT HWND WINAPI GetLastActivePopup(HWND hwnd);
IMPORT BOOL WINAPI IsHungAppWindow(HWND hwnd);
IMPORT HWND WINAPI GetDesktopWindow(void);
IMPORT BOOL WINAPI EnumChildWindows(HWND parent, WNDENUMPROC proc, LPARAM data);
IMPORT BOOL WINAPI EnumWindows(WNDENUMPROC proc, LPARAM data);

static int stop_after;
static int calls;
static HWND victim;
/* 他のプロセスのウィンドウも来る列挙で、このゲストのウィンドウだけを書く。 */
static int others_silent;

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
    if (others_silent && named(hwnd)[0] == 'o') {
        return TRUE;
    }
    put("  visit ");
    put(named(hwnd));
    put(" data=");
    put_hex((DWORD)data);
    put("\r\n");
    calls++;
    SetLastError(0x77);
    if (victim != NULL) {
        DestroyWindow(victim);
        victim = NULL;
    }
    return calls == stop_after ? 0 : others_silent ? TRUE : 0x10;
}

static void walked(const char *name, const char *of, BOOL got) {
    answer(name, of, got == 1 ? "true" : got == 0 ? "false" : got == 0x10 ? "last" : "odd");
}

static void children(const char *name, HWND parent, const char *of, int stop) {
    stop_after = stop;
    calls = 0;
    SetLastError(MARK);
    walked(name, of, EnumChildWindows(parent, visit, 0x55));
}

void entry(void) {
    int i;
    int j;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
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
    others_silent = 1;
    stop_after = 0;
    SetLastError(MARK);
    walked("windows", "all", EnumWindows(visit, 0x77));
    children("children.null", NULL, "null", 0);
    children("children.desktop", GetDesktopWindow(), "desktop", 0);
    victim = tree[FRAMED];
    SetLastError(MARK);
    walked("windows.killed", "all", EnumWindows(visit, 0x77));
    others_silent = 0;
    victim = tree[SECOND];
    children("children.killed", tree[TOP], "top", 0);
    put("wintree: end\r\n");
    ExitProcess(42);
}
