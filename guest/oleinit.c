/*
 * OLE の初期化 (ole32 の OleInitialize・OleUninitialize) を問うゲスト。体験版 206195984562 の WinRAR の自己解凍書庫は、
 * 使用許諾の文を出す前に OleInitialize(NULL) を呼ぶ。
 *
 * - OleInitialize(NULL) を二度 (二度目の答え)、その後の CoInitialize(NULL) と CoUninitialize。
 * - OLE の初期化が作る見えない窓 (メッセージだけの窓の OleMainThreadWndClass・CLIPBRDWNDCLASS) の有る無し (FindWindowExA)。
 * - OleUninitialize を三度 (初期化の数より多い一度を含む) と、その後の窓の有る無し。
 * 各呼び出しの前に最後のエラーを 1234 にし、答えと最後のエラーを書く。
 */
#include "out.h"
#include "user.h"

typedef long HRESULT;

IMPORT HRESULT WINAPI OleInitialize(LPVOID reserved);
IMPORT void WINAPI OleUninitialize(void);
IMPORT HRESULT WINAPI CoInitialize(LPVOID reserved);
IMPORT void WINAPI CoUninitialize(void);

IMPORT HWND WINAPI FindWindowExA(HWND parent, HWND after, LPCSTR class_name, LPCSTR window_name);

#define MARK 1234u
#define HWND_MESSAGE ((HWND)(UINT_PTR)0xFFFFFFFDu)

static void report(const char *name, HRESULT result) {
    put(name);
    put("=");
    put_hex((DWORD)result);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

static void ole_init(const char *name) {
    HRESULT result;
    SetLastError(MARK);
    result = OleInitialize(0);
    report(name, result);
}

static void ole_uninit(const char *name) {
    SetLastError(MARK);
    OleUninitialize();
    put(name);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

static void window(const char *name, const char *class_name) {
    HWND found;
    SetLastError(MARK);
    found = FindWindowExA(HWND_MESSAGE, 0, class_name, 0);
    put(name);
    put(found != 0 ? " found" : " none");
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

void entry(void) {
    HRESULT result;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("oleinit: start\r\n");
    window("window.before.ole", "OleMainThreadWndClass");
    window("window.before.clip", "CLIPBRDWNDCLASS");
    ole_init("ole.first");
    ole_init("ole.second");
    SetLastError(MARK);
    result = CoInitialize(0);
    report("co.after_ole", result);
    SetLastError(MARK);
    CoUninitialize();
    put("co.uninit error=");
    put_hex(GetLastError());
    put("\r\n");
    window("window.ole", "OleMainThreadWndClass");
    window("window.clip", "CLIPBRDWNDCLASS");
    ole_uninit("ole.uninit.first");
    window("window.after_first.ole", "OleMainThreadWndClass");
    ole_uninit("ole.uninit.second");
    window("window.after_second.ole", "OleMainThreadWndClass");
    window("window.after_second.clip", "CLIPBRDWNDCLASS");
    ole_uninit("ole.uninit.extra");
    put("oleinit: end\r\n");
    ExitProcess(42);
}
