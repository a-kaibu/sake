/*
 * 幾つかのスレッドが COM を初期化しているときに、windowscodecs がいつ降りるかの測定。
 *
 * 本体のスレッドが COM を初期化したまま、別のスレッドが初期化・工場の作成・解放・終わりを行う。形は、別のスレッドのアパートメント
 * (0 は複数のスレッド、2 は一本のスレッド) と、本体のスレッドが工場を持つか。行の値は windowscodecs が読み込まれているか。
 */
#include "wic.h"

IMPORT HRESULT WINAPI CoInitializeEx(LPVOID reserved, DWORD model);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT HANDLE WINAPI CreateThread(void *security, DWORD stack, DWORD(WINAPI *start)(void *), void *value, DWORD flags, DWORD *id);

static void *made(void) {
    void *wic = NULL;
    show(" create", CoCreateInstance(&CLSID_WIC1, NULL, 1, &IID_WICFACTORY, &wic));
    return wic;
}

static void loaded(const char *name) {
    line(name, GetModuleHandleA("windowscodecs.dll") != NULL);
}

/* 初期化して (creates なら工場を作って放して) 終える。 */
struct Work {
    DWORD model;
    int creates;
};

static DWORD WINAPI worker(void *value) {
    const struct Work *work = value;
    show(" initialize", CoInitializeEx(NULL, work->model));
    if (work->creates) {
        RELEASE(made());
        loaded(" created");
    }
    SetLastError(MARK);
    CoUninitialize();
    line(" error", GetLastError());
    loaded(" uninitialized");
    return 0;
}

static void turn(const char *name, DWORD model, int creates) {
    struct Work work;
    HANDLE thread;
    work.model = model;
    work.creates = creates;
    put(name);
    put("\r\n");
    thread = CreateThread(NULL, 0, worker, &work, 0, NULL);
    WaitForSingleObject(thread, INFINITE);
    CloseHandle(thread);
    loaded(" ended");
}

static void set(const char *name, DWORD own, DWORD other) {
    void *wic;
    put(name);
    put("\r\n");
    CoInitializeEx(NULL, own);
    turn("worker creates", other, 1);
    turn("worker creates again", other, 1);
    wic = made();
    turn("main holds", other, 1);
    turn("main holds, worker only initializes", other, 0);
    RELEASE(wic);
    loaded("released");
    turn("main released", other, 0);
    CoUninitialize();
    loaded("uninitialized");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    set("single, single", 2, 2);
    set("single, multi", 2, 0);
    set("multi, single", 0, 2);
    set("multi, multi", 0, 0);
    put("wicthread: end\r\n");
    ExitProcess(42);
}
