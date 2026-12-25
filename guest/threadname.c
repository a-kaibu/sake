/*
 * スレッドの説明 (rg.exe はスレッドの初めに SetThreadDescription で名前を付ける)。
 *
 * - set: SetThreadDescription の答えと最後のエラー (前に MARK にする)。
 * - get: GetThreadDescription の答え、指し先が NULL か、文字の数と中身、ブロックの大きさ。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT HANDLE WINAPI GetCurrentThread(void);
IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT HANDLE WINAPI CreateEventA(void *security, BOOL manual, BOOL set, const char *name);
IMPORT LONG WINAPI SetThreadDescription(HANDLE thread, const WCHAR *name);
IMPORT LONG WINAPI GetThreadDescription(HANDLE thread, WCHAR **name);
IMPORT __SIZE_TYPE__ WINAPI LocalSize(HANDLE memory);
IMPORT HANDLE WINAPI LocalFree(HANDLE memory);

#define MARK 1234u
#define LONGEST 32766

static WCHAR big[LONGEST + 2];

static void set(const char *what, HANDLE thread, const WCHAR *name) {
    LONG result;
    SetLastError(MARK);
    result = SetThreadDescription(thread, name);
    put(what);
    put(": set=");
    put_hex((DWORD)result);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

static void get(const char *what, HANDLE thread) {
    WCHAR *name = (WCHAR *)(__UINTPTR_TYPE__)MARK;
    LONG result;
    DWORD length = 0, i;
    SetLastError(MARK);
    result = GetThreadDescription(thread, &name);
    put(what);
    put(": get=");
    put_hex((DWORD)result);
    put(" error=");
    put_hex(GetLastError());
    if (name == NULL || name == (WCHAR *)(__UINTPTR_TYPE__)MARK) {
        put(name == NULL ? " null" : " kept");
    } else {
        while (name[length]) length++;
        put(" length=");
        put_hex(length);
        put(" size=");
        put_hex((DWORD)LocalSize(name));
        put(" units=");
        for (i = 0; i < length && i < 8; i++) {
            put_hex(name[i]);
            put(",");
        }
        LocalFree(name);
    }
    put("\r\n");
}

static DWORD WINAPI worker(LPVOID parameter) {
    static const WCHAR name[] = {'w', 'o', 'r', 'k', 0};
    (void)parameter;
    get("worker.first", GetCurrentThread());
    set("worker.name", GetCurrentThread(), name);
    get("worker.named", GetCurrentThread());
    return 7;
}

void entry(void) {
    /* 日本語と、対になっていないサロゲート。 */
    static const WCHAR name[] = {'m', 'a', 'i', 'n', 0x65E5, 0xD800, 0};
    static const WCHAR other[] = {'x', 0};
    static const WCHAR empty[] = {0};
    HANDLE thread, event;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("threadname: start\r\n");

    get("main.first", GetCurrentThread());
    set("main.name", GetCurrentThread(), name);
    get("main.named", GetCurrentThread());
    set("main.empty", GetCurrentThread(), empty);
    get("main.emptied", GetCurrentThread());
    set("main.again", GetCurrentThread(), other);
    set("main.null", GetCurrentThread(), NULL);
    get("main.nulled", GetCurrentThread());

    for (i = 0; i < LONGEST + 1; i++) big[i] = 'a';
    big[LONGEST] = 0;
    set("long.fits", GetCurrentThread(), big);
    get("long.fits", GetCurrentThread());
    big[LONGEST] = 'a';
    big[LONGEST + 1] = 0;
    set("long.over", GetCurrentThread(), big);
    get("long.kept", GetCurrentThread());

    set("bad.handle", (HANDLE)(__UINTPTR_TYPE__)0x1234, other);
    get("bad.handle", (HANDLE)(__UINTPTR_TYPE__)0x1234);
    event = CreateEventA(NULL, TRUE, FALSE, NULL);
    set("event.handle", event, other);
    get("event.handle", event);
    CloseHandle(event);
    set("process.handle", GetCurrentProcess(), other);
    get("process.handle", GetCurrentProcess());

    thread = CreateThread(NULL, 0, worker, NULL, 0, NULL);
    line("wait", WaitForSingleObject(thread, INFINITE));
    get("ended", thread);
    set("ended", thread, other);
    get("ended.named", thread);
    CloseHandle(thread);
    set("closed", thread, other);

    put("threadname: end\r\n");
    ExitProcess(42);
}
