/*
 * COM の初期化の縦断シナリオ (ole32 の CoInitialize・CoUninitialize)。NScripter は起動で CoInitialize(NULL) を呼び、終わりに
 * CoUninitialize を呼ぶ。
 *
 * - 初期化の前の CoUninitialize。
 * - CoInitialize(NULL) を二度 (二度目は S_FALSE か)、NULL でない予約の引数。
 * - 同じ回数の CoUninitialize の後の CoInitialize (初めに戻るか)。
 * - 初期化したスレッドの他のスレッドの CoInitialize と CoUninitialize (回数はスレッドごとか)。
 * 各呼び出しの前に最後のエラーを 1234 にし、答えと最後のエラーを書く。
 */
#include "out.h"

typedef long HRESULT;

IMPORT HRESULT WINAPI CoInitialize(LPVOID reserved);
IMPORT void WINAPI CoUninitialize(void);

#define MARK 1234u

static void init(const char *name, LPVOID reserved) {
    HRESULT result;
    SetLastError(MARK);
    result = CoInitialize(reserved);
    put(name);
    put("=");
    put_hex((DWORD)result);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

static void uninit(const char *name) {
    SetLastError(MARK);
    CoUninitialize();
    put(name);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

static DWORD WINAPI other(LPVOID unused) {
    (void)unused;
    init("thread.init", NULL);
    uninit("thread.uninit");
    uninit("thread.extra");
    return 0;
}

void entry(void) {
    HANDLE thread;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("coinit: start\r\n");
    uninit("uninit.before");
    init("init.first", NULL);
    init("init.second", NULL);
    init("init.reserved", (LPVOID)1);
    uninit("uninit.first");
    uninit("uninit.second");
    init("init.again", NULL);
    uninit("uninit.again");
    uninit("uninit.extra");
    init("init.main", NULL);
    thread = CreateThread(NULL, 0, other, NULL, 0, NULL);
    WaitForSingleObject(thread, 0xFFFFFFFFu);
    CloseHandle(thread);
    uninit("uninit.main");
    put("coinit: end\r\n");
    ExitProcess(42);
}
