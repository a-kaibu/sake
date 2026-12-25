/*
 * CoCreateInstance でタスクバーの一覧 (CLSID_TaskbarList) を作り、見えるウィンドウの進み具合を知らせる縦断シナリオ。体験版 c02c の Inno Setup は、
 * インストールの始めに ITaskbarList3 を作り、HrInit の後、進み具合を SetProgressState と SetProgressValue で知らせる。
 *
 * IID (IUnknown・ITaskbarList・ITaskbarList2・ITaskbarList3・ITaskbarList4・無いもの)、参照の数、IID どうしのポインタの同じか、メソッドの答えと
 * 最後のエラーを書く。各呼び出しの前に最後のエラーを 1234、出力先を 0xCCCCCCCC にする。成功した CoCreateInstance の最後のエラーは、サーバを初めて
 * 載せるときの DLL の探し方の名残なので、変わったかどうかだけを書く。
 */
#include "out.h"
#include "user.h"

typedef long HRESULT;
typedef struct {
    DWORD first;
    unsigned short second;
    unsigned short third;
    unsigned char rest[8];
} GUID;

#define MARK 1234u
#define FILL ((void *)0xCCCCCCCCu)

static const GUID CLSID_TASKBAR = {0x56fdf344, 0xfd6d, 0x11d0, {0x95, 0x8a, 0x00, 0x60, 0x97, 0xc9, 0xa0, 0x90}};
static const GUID IID_UNKNOWN = {0x00000000, 0x0000, 0x0000, {0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}};
static const GUID IID_LIST = {0x56fdf342, 0xfd6d, 0x11d0, {0x95, 0x8a, 0x00, 0x60, 0x97, 0xc9, 0xa0, 0x90}};
static const GUID IID_LIST2 = {0x602d4995, 0xb13a, 0x429b, {0xa6, 0x6e, 0x19, 0x35, 0xe4, 0x4f, 0x43, 0x17}};
static const GUID IID_LIST3 = {0xea1afb91, 0x9e28, 0x4b86, {0x90, 0xe9, 0x9e, 0x9f, 0x8a, 0x5e, 0xef, 0xaf}};
static const GUID IID_LIST4 = {0xc43dc798, 0x95d1, 0x4bea, {0x90, 0x30, 0xbb, 0x99, 0xe2, 0x98, 0x3a, 0x1a}};
static const GUID IID_OTHER = {0x56a868a9, 0x0ad4, 0x11ce, {0xb0, 0x3a, 0x00, 0x20, 0xaf, 0x0b, 0xa7, 0x70}};

IMPORT HRESULT WINAPI CoInitialize(LPVOID reserved);
IMPORT void WINAPI CoUninitialize(void);
IMPORT HRESULT WINAPI CoCreateInstance(const GUID *clsid, void *outer, DWORD context, const GUID *iid, void **object);

typedef HRESULT(WINAPI *QIFN)(void *self, const GUID *iid, void **out);
typedef DWORD(WINAPI *REFFN)(void *self);
typedef HRESULT(WINAPI *WINDOWFN)(void *self, HWND hwnd);
typedef HRESULT(WINAPI *STATEFN)(void *self, HWND hwnd, DWORD state);
typedef HRESULT(WINAPI *VALUEFN)(void *self, HWND hwnd, unsigned long long done, unsigned long long total);

#define CALL(object, slot, type) ((type)(*(void ***)(object))[slot])

static void answer(const char *name, HRESULT hr) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex((DWORD)hr);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void *make(const char *name, const GUID *iid) {
    void *object = FILL;
    HRESULT hr;
    DWORD error;
    SetLastError(MARK);
    hr = CoCreateInstance(&CLSID_TASKBAR, NULL, 1, iid, &object);
    error = GetLastError();
    put(name);
    put("=");
    put_hex((DWORD)hr);
    put(" out=");
    put(object == NULL ? "null" : object == FILL ? "untouched" : "object");
    put(hr == 0 ? " changed=" : " error=");
    put_hex(hr == 0 ? error != MARK : error);
    put("\r\n");
    return hr == 0 ? object : NULL;
}

static void cross(const char *name, void *object, const GUID *iid) {
    void *got = FILL;
    HRESULT hr;
    SetLastError(MARK);
    hr = CALL(object, 0, QIFN)(object, iid, &got);
    answer(name, hr);
    line("  out", got == NULL ? 0u : got == FILL ? 2u : got == object ? 1u : 3u);
    if (hr == 0) {
        line("  release", CALL(got, 2, REFFN)(got));
    }
}

static void progress(const char *name, void *list, HWND hwnd) {
    put(name);
    put("\r\n");
    SetLastError(MARK);
    answer("  state.normal", CALL(list, 10, STATEFN)(list, hwnd, 2));
    SetLastError(MARK);
    answer("  value.start", CALL(list, 9, VALUEFN)(list, hwnd, 0, 1000));
    SetLastError(MARK);
    answer("  value.half", CALL(list, 9, VALUEFN)(list, hwnd, 500, 1000));
    SetLastError(MARK);
    answer("  value.over", CALL(list, 9, VALUEFN)(list, hwnd, 1001, 1000));
    SetLastError(MARK);
    answer("  value.zero", CALL(list, 9, VALUEFN)(list, hwnd, 0, 0));
    SetLastError(MARK);
    answer("  state.marquee", CALL(list, 10, STATEFN)(list, hwnd, 1));
    SetLastError(MARK);
    answer("  state.error", CALL(list, 10, STATEFN)(list, hwnd, 4));
    SetLastError(MARK);
    answer("  state.other", CALL(list, 10, STATEFN)(list, hwnd, 3));
    SetLastError(MARK);
    answer("  state.none", CALL(list, 10, STATEFN)(list, hwnd, 0));
}

void entry(void) {
    void *list;
    void *other;
    HWND hwnd;
    WNDCLASSA wc = {0};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("taskbar: start\r\n");
    make("uninitialized", &IID_LIST3);
    line("initialize", (DWORD)CoInitialize(NULL));
    list = make("list3", &IID_LIST3);
    wc.proc = DefWindowProcA;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "SakeApp";
    RegisterClassA(&wc);
    /* VCL のアプリケーションのウィンドウ (大きさの無い、見えるポップアップ)。 */
    hwnd = CreateWindowExA(0, "SakeApp", "taskbar", 0x94CA0000u, 512, 384, 0, 0, NULL, NULL, wc.instance, NULL);
    progress("before.init", list, hwnd);
    SetLastError(MARK);
    answer("init", CALL(list, 3, REFFN)(list));
    SetLastError(MARK);
    answer("init.again", CALL(list, 3, REFFN)(list));
    progress("window", list, hwnd);
    progress("null", list, NULL);
    progress("no_window", list, (HWND)0x7FFFFFF0u);
    line("addref", CALL(list, 1, REFFN)(list));
    line("release", CALL(list, 2, REFFN)(list));
    cross("query.unknown", list, &IID_UNKNOWN);
    cross("query.list", list, &IID_LIST);
    cross("query.list2", list, &IID_LIST2);
    cross("query.list3", list, &IID_LIST3);
    cross("query.list4", list, &IID_LIST4);
    cross("query.other", list, &IID_OTHER);
    other = make("unknown", &IID_UNKNOWN);
    line("unknown.last", CALL(other, 2, REFFN)(other));
    make("other", &IID_OTHER);
    DestroyWindow(hwnd);
    SetLastError(MARK);
    line("last", CALL(list, 2, REFFN)(list));
    line("last.error", GetLastError());
    CoUninitialize();
    put("taskbar: exit\r\n");
    ExitProcess(42);
}
