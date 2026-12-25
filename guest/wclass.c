/*
 * W の GetWindowTextLengthW と UnregisterClassW の答えと最後のエラー。クラスは W と A の両方を登録し、A と W の解除を取り違えた
 * ときの答えも書く。
 */
#include "out.h"
#include "user.h"
#include "winlog.h"

typedef unsigned short WCHAR;
typedef const WCHAR *LPCWSTR;

typedef struct {
    UINT size, style;
    void *proc;
    int class_extra, window_extra;
    HINSTANCE instance;
    HANDLE icon, cursor, background;
    LPCWSTR menu_name, class_name;
    HANDLE small_icon;
} WNDCLASSEXW;

IMPORT unsigned short WINAPI RegisterClassExW(const WNDCLASSEXW *wc);
IMPORT LRESULT WINAPI DefWindowProcW(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT HWND WINAPI CreateWindowExW(DWORD ex, LPCWSTR class_name, LPCWSTR title, DWORD style, int x, int y, int w, int h, HWND parent, HMENU menu, HINSTANCE instance, void *param);
IMPORT BOOL WINAPI SetWindowTextW(HWND hwnd, LPCWSTR text);
IMPORT int WINAPI GetWindowTextLengthW(HWND hwnd);
IMPORT BOOL WINAPI UnregisterClassW(LPCWSTR class_name, HINSTANCE instance);
IMPORT BOOL WINAPI UnregisterClassA(const char *class_name, HINSTANCE instance);

static void report(const char *name, DWORD result) {
    DWORD error = GetLastError();
    put_value(name, result);
    put_value(" error", error);
    put("\r\n");
}

#define TRY(name, call) \
    do { \
        SetLastError(MARK); \
        report(name, (DWORD)(call)); \
    } while (0)

static unsigned short wide(HINSTANCE instance, LPCWSTR name) {
    WNDCLASSEXW wc = {0};
    wc.size = sizeof wc;
    wc.proc = (void *)DefWindowProcW;
    wc.instance = instance;
    wc.class_name = name;
    return RegisterClassExW(&wc);
}

static void narrow(HINSTANCE instance, const char *name) {
    WNDCLASSA wc = {0};
    wc.proc = DefWindowProcA;
    wc.instance = instance;
    wc.class_name = name;
    RegisterClassA(&wc);
}

void entry(void) {
    HINSTANCE instance = GetModuleHandleA(NULL);
    unsigned short atom;
    HWND hwnd;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    atom = wide(instance, L"SakeWide");
    hwnd = CreateWindowExW(0, L"SakeWide", L"hello", WS_POPUP, 0, 0, 40, 40, NULL, NULL, instance, NULL);
    TRY("length", GetWindowTextLengthW(hwnd));
    SetWindowTextW(hwnd, L"");
    TRY("length empty", GetWindowTextLengthW(hwnd));
    SetWindowTextW(hwnd, L"abcdefghij");
    TRY("length set", GetWindowTextLengthW(hwnd));
    TRY("length null", GetWindowTextLengthW(NULL));
    TRY("alive", UnregisterClassW(L"SakeWide", instance));
    DestroyWindow(hwnd);
    TRY("length gone", GetWindowTextLengthW(hwnd));
    TRY("other module", UnregisterClassW(L"SakeWide", GetModuleHandleA("user32.dll")));
    TRY("by name other case", UnregisterClassW(L"SAKEWIDE", instance));
    TRY("again", UnregisterClassW(L"SakeWide", instance));
    atom = wide(instance, L"SakeWide");
    TRY("by atom", UnregisterClassW((LPCWSTR)(UINT_PTR)atom, instance));
    TRY("atom again", UnregisterClassW((LPCWSTR)(UINT_PTR)atom, instance));
    TRY("atom again by A", UnregisterClassA((const char *)(UINT_PTR)atom, instance));
    wide(instance, L"SakeWide");
    TRY("wide class by A", UnregisterClassA("SakeWide", instance));
    narrow(instance, "SakeNarrow");
    TRY("narrow class by W", UnregisterClassW(L"SakeNarrow", instance));
    ExitProcess(42);
}
