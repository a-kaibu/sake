/*
 * スレッドのエラーの情報 (oleaut32 の SetErrorInfo・GetErrorInfo)。
 *
 * 各行は、呼び出しの中でオブジェクトに届いた呼び出し (書き方は guest/unknown.h)、答え、変わった最後のエラー (`!<値>`)、GetErrorInfo が書いた
 * 番地 (オブジェクトの名前、NULL は 0、書かなければ kept)。COM を初期化する前・した後・終えた後と、他のスレッドで行う。
 */
#include "unknown.h"

IMPORT long WINAPI SetErrorInfo(DWORD reserved, void *info);
IMPORT long WINAPI GetErrorInfo(DWORD reserved, void **info);
IMPORT long WINAPI CoInitialize(void *reserved);
IMPORT void WINAPI CoUninitialize(void);

static Unknown first = {UNKNOWN, 'a', 1};
static Unknown second = {UNKNOWN, 'b', 1};

static void answer(long got) {
    DWORD error = GetLastError();
    add('=');
    add_number((DWORD)got);
    add_error(error);
}

static void set(const char *label, DWORD reserved, void *info) {
    add_text(label);
    SetLastError(MARK);
    answer(SetErrorInfo(reserved, info));
    finish();
}

static void get(const char *label, DWORD reserved) {
    void *info = (void *)0x5A5A5A5Au;
    add_text(label);
    SetLastError(MARK);
    answer(GetErrorInfo(reserved, &info));
    add_text(info == NULL ? " 0" : info == &first ? " a" : info == &second ? " b" : " kept");
    finish();
}

/* 全ての使い方の一巡り。 */
static void round(void) {
    get("get.none", 0);
    set("set.none", 0, NULL);
    set("set.reserved", 1, &first);
    get("get.reserved", 1);
    set("set.a", 0, &first);
    get("get.a", 0);
    get("get.again", 0);
    set("set.a", 0, &first);
    set("set.b", 0, &second);
    set("set.same", 0, &second);
    get("get.reserved.kept", 1);
    set("set.reserved.kept", 1, NULL);
    get("get.b", 0);
    set("set.a", 0, &first);
    set("set.clear", 0, NULL);
    get("get.cleared", 0);
}

static DWORD WINAPI other(LPVOID unused) {
    (void)unused;
    get("thread.get", 0);
    set("thread.set", 0, &second);
    get("thread.get.b", 0);
    return 0;
}

void entry(void) {
    HANDLE thread;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("errinfo: start\r\n");
    round();
    set("before.set", 0, &first);
    add_text("init");
    SetLastError(MARK);
    answer(CoInitialize(NULL));
    finish();
    get("init.get", 0);
    round();
    set("main.set", 0, &first);
    thread = CreateThread(NULL, 0, other, NULL, 0, NULL);
    WaitForSingleObject(thread, 0xFFFFFFFFu);
    CloseHandle(thread);
    get("main.get", 0);
    set("main.set", 0, &first);
    add_text("uninit");
    SetLastError(MARK);
    CoUninitialize();
    answer(0);
    finish();
    get("uninit.get", 0);
    round();
    put("errinfo: end\r\n");
    ExitProcess(42);
}
