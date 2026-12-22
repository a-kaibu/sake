/*
 * GetDesktopWindow のウィンドウへの問い合わせ (user32 の GetWindowInfo・RealGetWindowClassA・GetLastActivePopup・GetWindowWord・IsHungAppWindow・
 * GetAncestor・IsChild・ChildWindowFromPoint)。画面の大きさとハンドルは実行する機械で違うので、GetSystemMetrics・GetDesktopWindow と
 * 等しいかだけを書く。
 */
#include "wintree.h"

IMPORT HWND WINAPI GetDesktopWindow(void);
IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT BOOL WINAPI GetWindowInfo(HWND hwnd, DWORD *info);
IMPORT UINT WINAPI RealGetWindowClassA(HWND hwnd, char *text, UINT size);
IMPORT HWND WINAPI GetLastActivePopup(HWND hwnd);
IMPORT unsigned short WINAPI GetWindowWord(HWND hwnd, int index);
IMPORT unsigned short WINAPI SetWindowWord(HWND hwnd, int index, unsigned short value);
IMPORT BOOL WINAPI IsHungAppWindow(HWND hwnd);
IMPORT HWND WINAPI GetAncestor(HWND hwnd, UINT flags);
IMPORT BOOL WINAPI IsChild(HWND parent, HWND hwnd);
IMPORT HWND WINAPI ChildWindowFromPoint(HWND parent, POINT point);
IMPORT HWND WINAPI RealChildWindowFromPoint(HWND parent, POINT point);

static HWND desktop;

static void answer(const char *name, DWORD got) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    if (got == (DWORD)desktop) {
        put("desktop");
    } else {
        put_hex(got);
    }
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(MARK);
}

void entry(void) {
    DWORD fields[15];
    char text[20];
    POINT outside;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    plant();
    desktop = GetDesktopWindow();
    put("deskinfo: start\r\n");
    fields[0] = 60;
    SetLastError(MARK);
    answer("info", (DWORD)GetWindowInfo(desktop, fields));
    for (i = 1; i < 9; i++) {
        put(fields[i] == 0 ? " zero" : fields[i] == (DWORD)GetSystemMetrics(0) ? " width" : fields[i] == (DWORD)GetSystemMetrics(1) ? " height" : " other");
    }
    for (i = 9; i < 15; i++) {
        put(" ");
        put_hex(fields[i]);
    }
    put("\r\n");
    SetLastError(MARK);
    answer("class", RealGetWindowClassA(desktop, text, 20));
    put(text);
    put("\r\n");
    answer("popup", (DWORD)GetLastActivePopup(desktop));
    answer("word.get", GetWindowWord(desktop, 0));
    answer("word.set", SetWindowWord(desktop, 0, 1));
    answer("word.wild", GetWindowWord(desktop, 100));
    answer("hung", (DWORD)IsHungAppWindow(desktop));
    answer("parent", (DWORD)GetAncestor(desktop, 1));
    answer("root", (DWORD)GetAncestor(desktop, 2));
    answer("owner", (DWORD)GetAncestor(desktop, 3));
    answer("child.top", (DWORD)IsChild(desktop, tree[TOP]));
    answer("child.left", (DWORD)IsChild(desktop, tree[LEFT]));
    answer("child.self", (DWORD)IsChild(desktop, desktop));
    answer("child.above", (DWORD)IsChild(tree[TOP], desktop));
    outside.x = -30000;
    outside.y = -30000;
    answer("point", (DWORD)ChildWindowFromPoint(desktop, outside));
    answer("real", (DWORD)RealChildWindowFromPoint(desktop, outside));
    put("deskinfo: end\r\n");
    ExitProcess(42);
}
