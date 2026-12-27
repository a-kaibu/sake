/*
 * ドラッグして落とす先の登録 (ole32 の RegisterDragDrop と RevokeDragDrop、Notepad++)。
 *
 * 各行は、呼び出しの中で先のオブジェクトに届いた呼び出し (書き方は guest/unknown.h)、答え、変わった最後のエラー (`!<値>`)。
 * OLE を初期化する前、CoInitialize だけの後、初期化した後、終えた後で呼び、登録の置くプロパティと、登録したまま壊した
 * ウィンドウも見る。プロパティの列挙は 32 ビットだけで行う。
 */
#include "unknown.h"

typedef unsigned short WCHAR;
typedef void *HWND;
typedef BOOL(WINAPI *PROPENUMPROCW)(HWND, const WCHAR *, void *);

IMPORT long WINAPI RegisterDragDrop(HWND window, void *target);
IMPORT long WINAPI RevokeDragDrop(HWND window);
IMPORT long WINAPI OleInitialize(void *reserved);
IMPORT void WINAPI OleUninitialize(void);
IMPORT long WINAPI CoInitialize(void *reserved);
IMPORT void WINAPI CoUninitialize(void);
typedef struct {
    unsigned int style;
    void *proc;
    int class_extra, window_extra;
    void *instance, *icon, *cursor, *background;
    const WCHAR *menu_name, *class_name;
} WNDCLASSW;

#ifdef _WIN64
typedef unsigned long long WPARAM;
typedef long long LPARAM, LRESULT;
#else
typedef unsigned long WPARAM;
typedef long LPARAM, LRESULT;
#endif

IMPORT LRESULT WINAPI DefWindowProcW(HWND window, unsigned int message, WPARAM wparam, LPARAM lparam);
IMPORT unsigned short WINAPI RegisterClassW(const WNDCLASSW *wanted);
IMPORT HWND WINAPI CreateWindowExW(DWORD ex, const WCHAR *cls, const WCHAR *title, DWORD style, int x, int y, int w, int h, HWND parent, void *menu, void *instance, void *param);
IMPORT BOOL WINAPI DestroyWindow(HWND window);
IMPORT HWND WINAPI GetDesktopWindow(void);
IMPORT void *WINAPI GetPropW(HWND window, const WCHAR *name);
#ifndef _WIN64
IMPORT int WINAPI EnumPropsW(HWND window, PROPENUMPROCW proc);
#endif

static Unknown first = {UNKNOWN, 'a', 1};
static Unknown second = {UNKNOWN, 'b', 1};

static void answer(long got) {
    DWORD error = GetLastError();
    add('=');
    add_number((DWORD)got);
    add_error(error);
}

static void reg(const char *label, HWND window, void *target) {
    add_text(label);
    SetLastError(MARK);
    answer(RegisterDragDrop(window, target));
    finish();
}

static void revoke(const char *label, HWND window) {
    add_text(label);
    SetLastError(MARK);
    answer(RevokeDragDrop(window));
    finish();
}

#ifndef _WIN64
static BOOL WINAPI each(HWND window, const WCHAR *name, void *data) {
    (void)window;
    add(' ');
    /* 整数のアトムの名前は番地でないので書かない。 */
    if (((unsigned long long)name >> 16) == 0) {
        add('#');
    } else {
        while (*name != 0) {
            add((char)*name++);
        }
    }
    add_text(data == &first ? ":a" : data == &second ? ":b" : data == NULL ? ":0" : ":other");
    return TRUE;
}
#endif

static void properties(const char *label, HWND window) {
    static const WCHAR NAME[] = L"OleDropTargetInterface";
    void *held = GetPropW(window, NAME);
    add_text(label);
    add_text(held == &first ? " a" : held == &second ? " b" : held == NULL ? " 0" : " other");
#ifndef _WIN64
    add_text(" [");
    EnumPropsW(window, each);
    add_text(" ]");
#endif
    finish();
}

static const WCHAR CLASS[] = L"sakeDrop";

static void call(const char *label, long (*run)(void)) {
    add_text(label);
    SetLastError(MARK);
    answer(run());
    finish();
}

static long ole_init(void) {
    return OleInitialize(NULL);
}

static long com_init(void) {
    return CoInitialize(NULL);
}

static long ole_uninit(void) {
    OleUninitialize();
    return 0;
}

static long com_uninit(void) {
    CoUninitialize();
    return 0;
}

static HWND shared_window;

static DWORD WINAPI from_thread(LPVOID unused) {
    (void)unused;
    reg("thread.register", shared_window, &first);
    revoke("thread.revoke", shared_window);
    return 0;
}

static void on_thread(void) {
    HANDLE thread = CreateThread(NULL, 0, from_thread, NULL, 0, NULL);
    WaitForSingleObject(thread, 0xFFFFFFFFu);
    CloseHandle(thread);
}

static HWND make(HWND parent, DWORD style) {
    return CreateWindowExW(0, CLASS, CLASS, style, 0, 0, 40, 40, parent, NULL, NULL, NULL);
}

static void define_class(void) {
    static WNDCLASSW wanted;
    wanted.proc = (void *)DefWindowProcW;
    wanted.class_name = CLASS;
    RegisterClassW(&wanted);
}

void entry(void) {
    HWND window, child, other;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dragdrop: start\r\n");
    define_class();
    window = make(NULL, 0);
    child = make(window, 0x40000000u);
    other = make(NULL, 0);
    reg("before.register", window, &first);
    reg("before.null", NULL, NULL);
    reg("before.null.window", NULL, &first);
    revoke("before.revoke", window);
    revoke("before.revoke.null", NULL);
    call("coinit", com_init);
    reg("com.register", window, &first);
    CoUninitialize();
    call("oleinit", ole_init);
    reg("null.window", NULL, &first);
    reg("null.target", window, NULL);
    reg("null.both", NULL, NULL);
    reg("desktop", GetDesktopWindow(), &first);
    revoke("desktop.revoke", GetDesktopWindow());
    properties("none", window);
    reg("window.a", window, &first);
    properties("held", window);
    reg("window.a.again", window, &first);
    reg("window.b", window, &second);
    reg("child.b", child, &second);
    revoke("window", window);
    properties("revoked", window);
    revoke("window.again", window);
    revoke("null", NULL);
    reg("window.b.after", window, &second);
    revoke("window.after", window);
    reg("other.a", other, &first);
    add_text("destroy");
    SetLastError(MARK);
    answer(DestroyWindow(other));
    finish();
    revoke("destroyed", other);
    reg("destroyed.again", other, &first);
    shared_window = window;
    on_thread();
    call("oleuninit", ole_uninit);
    reg("after.register", window, &first);
    reg("after.register.null.window", NULL, &first);
    reg("after.register.child", child, &first);
    revoke("after.revoke.window", window);
    properties("after.child", child);
    revoke("after.revoke.child", child);
    call("after.coinit", com_init);
    reg("after.coinit.register", window, &first);
    revoke("after.coinit.revoke.window", window);
    revoke("after.coinit.revoke.child", child);
    call("after.couninit", com_uninit);
    call("again.oleinit", ole_init);
    revoke("again.revoke.child", child);
    call("nest.oleinit", ole_init);
    reg("nest.register", window, &first);
    call("nest.oleuninit", ole_uninit);
    call("both.coinit", com_init);
    call("both.oleuninit", ole_uninit);
    properties("both.window", window);
    revoke("both.revoke", window);
    reg("both.register", window, &first);
    call("both.couninit", com_uninit);
    properties("last.window", window);
    revoke("last.revoke", window);
    DestroyWindow(window);
    put("dragdrop: done\r\n");
    ExitProcess(42);
}
