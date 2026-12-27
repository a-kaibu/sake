/*
 * 他の user32 の関数を先に呼んでも、プロセスで最初の SPI_GETNONCLIENTMETRICS が最後のエラーを 0 にするかを問う
 * ゲスト (x64 の Notepad++ が起動で呼ぶ関数)。
 *
 * 関数ごとに自分をもう一つ起こす。子は隠れたウィンドウを作り、その関数を一度呼び、最後のエラーを 1234 にして
 * SystemParametersInfoW(SPI_GETNONCLIENTMETRICS) を呼び、後の最後のエラーを終了コードにする (0 なら 0、1234 のままなら 1、他は 2)。
 * 0x1000 を足して返すので、子が起こせなかった番号と分かる。
 */
#include "out.h"

typedef void *HWND;
typedef unsigned short WCHAR;

typedef struct {
    DWORD size;
    void *reserved, *desktop, *title;
    DWORD x, y, width, height, columns, rows, fill, flags;
    unsigned short show, more_size;
    void *more;
    HANDLE input, output, error;
} STARTUPINFOA;

typedef struct {
    HANDLE process, thread;
    DWORD process_id, thread_id;
} PROCESS_INFORMATION;

typedef struct {
    DWORD size;
    LONG numbers[125];
} METRICS;

typedef struct {
    LONG left, top, right, bottom;
} RECT;

typedef struct {
    unsigned int style;
    void *proc;
    int class_extra, window_extra;
    void *instance, *icon, *cursor, *background;
    const WCHAR *menu_name, *class_name;
} WNDCLASSW;

typedef struct {
    DWORD size;
    unsigned int style;
    void *proc;
    int class_extra, window_extra;
    void *instance, *icon, *cursor, *background;
    const WCHAR *menu_name, *class_name;
    void *small_icon;
} WNDCLASSEXW;

IMPORT int __cdecl wsprintfW(WCHAR *out, const WCHAR *format, ...);
IMPORT BOOL WINAPI SetWindowSubclass(HWND window, void *proc, DWORD id, DWORD data);
IMPORT LONG WINAPI DefSubclassProc(HWND window, unsigned message, DWORD wparam, LONG lparam);
IMPORT HANDLE WINAPI GetModuleHandleW(const WCHAR *name);
IMPORT HANDLE WINAPI LoadIconW(HANDLE module, const WCHAR *name);
IMPORT HANDLE WINAPI LoadCursorW(HANDLE module, const WCHAR *name);
IMPORT unsigned short WINAPI RegisterClassExW(const WNDCLASSEXW *wanted);
IMPORT BOOL WINAPI GetWindowRect(HWND window, RECT *rect);
IMPORT BOOL WINAPI SystemParametersInfoW(unsigned action, unsigned param, void *out, unsigned flags);
IMPORT DWORD WINAPI GetModuleFileNameA(HANDLE module, char *name, DWORD size);
IMPORT BOOL WINAPI CreateProcessA(const char *image, char *command, void *process, void *thread, BOOL inherit, DWORD flags, void *environment, const char *directory, STARTUPINFOA *startup, PROCESS_INFORMATION *made);
IMPORT BOOL WINAPI GetExitCodeProcess(HANDLE process, DWORD *code);
IMPORT unsigned short WINAPI RegisterClassW(const WNDCLASSW *wanted);
IMPORT HWND WINAPI CreateWindowExW(DWORD ex, const WCHAR *cls, const WCHAR *title, DWORD style, int x, int y, int w, int h, HWND parent, void *menu, void *instance, void *param);
IMPORT LONG WINAPI DefWindowProcW(HWND window, unsigned message, DWORD wparam, LONG lparam);
IMPORT LONG WINAPI GetWindowLongW(HWND window, int index);
IMPORT LONG WINAPI SetWindowLongW(HWND window, int index, LONG value);
IMPORT LONG WINAPI SendMessageW(HWND window, unsigned message, DWORD wparam, LONG lparam);
IMPORT HWND WINAPI GetParent(HWND window);
IMPORT HWND WINAPI GetAncestor(HWND window, unsigned flags);
IMPORT BOOL WINAPI IsWindowVisible(HWND window);
IMPORT BOOL WINAPI GetClientRect(HWND window, RECT *rect);
IMPORT BOOL WINAPI InvalidateRect(HWND window, const RECT *rect, BOOL erase);
IMPORT int WINAPI GetDlgCtrlID(HWND window);
IMPORT HANDLE WINAPI GetMenu(HWND window);
IMPORT BOOL WINAPI RemoveMenu(HANDLE menu, unsigned at, unsigned flags);
IMPORT unsigned WINAPI RegisterClipboardFormatW(const WCHAR *name);
IMPORT unsigned WINAPI GetCaretBlinkTime(void);
IMPORT HANDLE WINAPI MonitorFromRect(const RECT *rect, unsigned flags);
IMPORT long WINAPI SetWindowTheme(HWND window, const WCHAR *app, const WCHAR *ids);
IMPORT long WINAPI RegisterDragDrop(HWND window, void *target);

#define MARK 1234u
#define MARKER 0x1000u

static const WCHAR CLASS[] = {'s', 'a', 'k', 'e', 'S', 'z', 0};
static const WCHAR FORMAT[] = {'s', 'a', 'k', 'e', 'F', 'm', 't', 0};
static const WCHAR EXTENDED[] = {'s', 'a', 'k', 'e', 'E', 'x', 0};
static const WCHAR EXPLORER[] = {'E', 'x', 'p', 'l', 'o', 'r', 'e', 'r', 0};

#define NAMES 25
static const char *const NAME[NAMES] = {
    "none", "DefWindowProcW", "GetWindowLongW", "SetWindowLongW", "GetMenu", "RemoveMenu", "RegisterClipboardFormatW",
    "GetCaretBlinkTime", "GetDlgCtrlID", "InvalidateRect", "RegisterDragDrop", "GetClientRect", "SetWindowTheme",
    "SendMessageW", "GetAncestor", "MonitorFromRect", "IsWindowVisible", "GetParent", "LoadIconW", "LoadCursorW",
    "RegisterClassExW", "GetWindowRect", "wsprintfW", "SetWindowSubclass", "all",
};

static LONG WINAPI passed(HWND window, unsigned message, DWORD wparam, LONG lparam, DWORD id, DWORD data) {
    (void)id;
    (void)data;
    return DefSubclassProc(window, message, wparam, lparam);
}

static void call(int index, HWND window) {
    RECT rect = {0, 0, 10, 10};
    if (index == 1 || index == NAMES - 1) DefWindowProcW(window, 0, 0, 0);
    if (index == 2 || index == NAMES - 1) GetWindowLongW(window, -16);
    if (index == 3 || index == NAMES - 1) SetWindowLongW(window, -21, 1);
    if (index == 4 || index == NAMES - 1) GetMenu(window);
    if (index == 5 || index == NAMES - 1) RemoveMenu(GetMenu(window), 0, 0);
    if (index == 6 || index == NAMES - 1) RegisterClipboardFormatW(FORMAT);
    if (index == 7 || index == NAMES - 1) GetCaretBlinkTime();
    if (index == 8 || index == NAMES - 1) GetDlgCtrlID(window);
    if (index == 9 || index == NAMES - 1) InvalidateRect(window, NULL, 0);
    if (index == 10 || index == NAMES - 1) RegisterDragDrop(window, NULL);
    if (index == 11 || index == NAMES - 1) GetClientRect(window, &rect);
    if (index == 12 || index == NAMES - 1) SetWindowTheme(window, EXPLORER, NULL);
    if (index == 13 || index == NAMES - 1) SendMessageW(window, 0, 0, 0);
    if (index == 14 || index == NAMES - 1) GetAncestor(window, 2);
    if (index == 15 || index == NAMES - 1) MonitorFromRect(&rect, 2);
    if (index == 16 || index == NAMES - 1) IsWindowVisible(window);
    if (index == 17 || index == NAMES - 1) GetParent(window);
    if (index == 18 || index == NAMES - 1) LoadIconW(NULL, (const WCHAR *)32512);
    if (index == 19 || index == NAMES - 1) LoadCursorW(NULL, (const WCHAR *)32512);
    if (index == 20 || index == NAMES - 1) {
        WNDCLASSEXW more = {sizeof more, 0, (void *)DefWindowProcW, 0, 0, GetModuleHandleW(NULL), NULL, NULL, NULL, NULL, EXTENDED, NULL};
        RegisterClassExW(&more);
    }
    if (index == 21 || index == NAMES - 1) GetWindowRect(window, &rect);
    if (index == 22 || index == NAMES - 1) {
        WCHAR text[32];
        wsprintfW(text, FORMAT, 0);
    }
    if (index == 23 || index == NAMES - 1) {
        SetWindowSubclass(window, (void *)passed, 1, 0);
        SendMessageW(window, 0, 0, 0);
    }
}

static void child(int index) {
    WNDCLASSW wanted = {0, 0, 0, 0, 0, 0, 0, 0, 0, 0};
    METRICS metrics;
    HWND window;
    DWORD error;
    wanted.proc = (void *)DefWindowProcW;
    wanted.class_name = CLASS;
    RegisterClassW(&wanted);
    window = CreateWindowExW(0, CLASS, CLASS, 0x80000000u, 0, 0, 100, 100, NULL, NULL, NULL, NULL);
    call(index, window);
    metrics.size = sizeof metrics;
    SetLastError(MARK);
    SystemParametersInfoW(0x29, sizeof metrics, &metrics, 0);
    error = GetLastError();
    ExitProcess(MARKER | (error == 0 ? 0u : error == MARK ? 1u : 2u));
}

static DWORD run(int index) {
    static char command[0x400];
    STARTUPINFOA startup = {0};
    PROCESS_INFORMATION made;
    DWORD code = 0;
    DWORD length;
    command[0] = '"';
    length = 1 + GetModuleFileNameA(NULL, command + 1, sizeof command - 16);
    command[length++] = '"';
    command[length++] = ' ';
    command[length++] = '#';
    command[length++] = (char)('A' + index);
    command[length] = 0;
    startup.size = sizeof startup;
    if (!CreateProcessA(NULL, command, NULL, NULL, 0, 0, NULL, NULL, &startup, &made)) {
        return GetLastError();
    }
    WaitForSingleObject(made.process, INFINITE);
    GetExitCodeProcess(made.process, &code);
    CloseHandle(made.thread);
    CloseHandle(made.process);
    return code;
}

void entry(void) {
    const char *command = GetCommandLineA();
    int index;
    while (*command != 0 && *command != '#') {
        command++;
    }
    if (*command == '#') {
        child(command[1] - 'A');
    }
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("oncesized: start\r\n");
    for (index = 0; index < NAMES; index++) {
        line(NAME[index], run(index));
    }
    put("oncesized: end\r\n");
    ExitProcess(42);
}
