/* 窓の上にあるものを書く。 */
#ifndef ZABOVE_H
#define ZABOVE_H
IMPORT LONG WINAPI GetWindowLongA(HWND hwnd, int index);
IMPORT HWND WINAPI GetWindow(HWND hwnd, UINT command);
IMPORT int WINAPI GetClassNameA(HWND hwnd, char *text, int size);
IMPORT DWORD WINAPI GetWindowThreadProcessId(HWND hwnd, DWORD *process);
static void above(HWND window, const char *when) {
    HWND at = window;
    DWORD own, process;
    char name[80];
    GetWindowThreadProcessId(window, &own);
    put("above ");
    put(when);
    put("\r\n");
    while ((at = GetWindow(at, 3)) != NULL) {
        DWORD ex = (DWORD)GetWindowLongA(at, -20);
        if (ex & 8) {
            continue;
        }
        name[0] = 0;
        GetClassNameA(at, name, 80);
        GetWindowThreadProcessId(at, &process);
        put("    ");
        put(name);
        put_value(" own", process == own);
        put_value(" style", (DWORD)GetWindowLongA(at, -16));
        put_value(" ex", ex);
        put_value(" owned", GetWindow(at, 4) == window);
        put("\r\n");
    }
}

#endif
