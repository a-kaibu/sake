/*
 * 終わるスレッドが、FLS の後始末と、持っているエラーの情報 (oleaut32 の SetErrorInfo) の Release を呼ぶ順。
 *
 * スレッドは COM を初期化し、FLS の値と情報を一つずつ持って終わる。行は後始末の関数と情報の関数の中で書く。
 * - alloc.first: FLS の番号を情報より先に置く。info.first: 情報を先に置く。
 */
#include "unknown.h"

typedef void (WINAPI *FLS_CALLBACK)(void *value);
IMPORT DWORD WINAPI FlsAlloc(FLS_CALLBACK callback);
IMPORT BOOL WINAPI FlsSetValue(DWORD index, void *value);
IMPORT long WINAPI SetErrorInfo(DWORD reserved, void *info);
IMPORT long WINAPI CoInitialize(void *reserved);

static DWORD WINAPI keep(Unknown *self) {
    return unknown_keep(self);
}

static DWORD WINAPI release(Unknown *self) {
    put("release\r\n");
    return unknown_release(self);
}

static const void *const ORDERED[3] = {(const void *)keep, (const void *)keep, (const void *)release};
static Unknown object = {ORDERED, 'a', 1};
static DWORD index;

static void WINAPI cleaned(void *value) {
    (void)value;
    put("fls\r\n");
}

static DWORD WINAPI fls_first(LPVOID unused) {
    (void)unused;
    put("alloc.first\r\n");
    FlsSetValue(index, &object);
    CoInitialize(NULL);
    SetErrorInfo(0, &object);
    return 0;
}

static DWORD WINAPI info_first(LPVOID unused) {
    (void)unused;
    put("info.first\r\n");
    CoInitialize(NULL);
    SetErrorInfo(0, &object);
    FlsSetValue(index, &object);
    return 0;
}

static void run(DWORD (WINAPI *start)(LPVOID)) {
    HANDLE thread = CreateThread(NULL, 0, start, NULL, 0, NULL);
    WaitForSingleObject(thread, 0xFFFFFFFFu);
    CloseHandle(thread);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("errorder: start\r\n");
    index = FlsAlloc(cleaned);
    run(fls_first);
    run(info_first);
    put("errorder: end\r\n");
    ExitProcess(42);
}
