/*
 * UTF-16 の名前でイベントとセマフォを作る縦断シナリオ (kernel32 の CreateEventW・CreateSemaphoreW・OpenEventW)。
 * mono.dll と Unity 5.6 は名前無しで作る。名前つきは A の版と同じ名前の空間にあることを確かめる。
 *
 * 行は、答えが NULL か・最後のエラー (前に 1234 にする) と、待った答え。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef const unsigned short *WSTR;
IMPORT HANDLE WINAPI CreateEventW(LPVOID security, BOOL manual, BOOL initial, WSTR name);
IMPORT HANDLE WINAPI CreateSemaphoreW(LPVOID security, LONG initial, LONG maximum, WSTR name);
IMPORT HANDLE WINAPI CreateSemaphoreA(LPVOID security, LONG initial, LONG maximum, LPCSTR name);
IMPORT BOOL WINAPI ReleaseSemaphore(HANDLE semaphore, LONG count, LONG *previous);

#define MARK 1234u

static void row(const char *name, HANDLE handle) {
    DWORD error = GetLastError();
    put(name);
    put(handle == NULL ? " null error=" : " made error=");
    put_hex(error);
    if (handle != NULL) {
        put(" wait=");
        put_hex(WaitForSingleObject(handle, 0));
        put(",");
        put_hex(WaitForSingleObject(handle, 0));
    }
    put("\r\n");
}

static HANDLE event(const char *name, BOOL manual, BOOL initial, WSTR text) {
    HANDLE handle;
    SetLastError(MARK);
    handle = CreateEventW(NULL, manual, initial, text);
    row(name, handle);
    return handle;
}

static HANDLE semaphore(const char *name, LONG initial, LONG maximum, WSTR text) {
    HANDLE handle;
    SetLastError(MARK);
    handle = CreateSemaphoreW(NULL, initial, maximum, text);
    row(name, handle);
    return handle;
}

void entry(void) {
    static const unsigned short NAME[] = {'s', 'a', 'k', 'e', '-', 's', 'y', 'n', 'c', 'w', 0};
    static const unsigned short UPPER[] = {'S', 'A', 'K', 'E', '-', 'S', 'Y', 'N', 'C', 'W', 0};
    static const unsigned short WIDE[] = {'s', 'a', 'k', 'e', '-', 0x30BD, 0};
    static const unsigned short EMPTY[] = {0};
    static const unsigned short SLASH[] = {'s', 'a', 'k', 'e', '\\', 'x', 0};
    static const unsigned short LOCAL[] = {'L', 'o', 'c', 'a', 'l', '\\', 's', 'a', 'k', 'e', '-', 's', 'y', 'n', 'c', 'w', 0};
    HANDLE handle, first;
    LONG previous = -1;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("syncw: start\r\n");
    event("event.manual.unset", TRUE, FALSE, NULL);
    event("event.manual.set", TRUE, TRUE, NULL);
    event("event.auto.unset", FALSE, FALSE, NULL);
    event("event.auto.set", FALSE, TRUE, NULL);
    event("event.empty", TRUE, TRUE, EMPTY);
    event("event.empty.again", TRUE, FALSE, EMPTY);
    first = event("event.named", TRUE, TRUE, NAME);
    event("event.named.again", FALSE, FALSE, NAME);
    event("event.named.upper", TRUE, FALSE, UPPER);
    event("event.named.local", TRUE, FALSE, LOCAL);
    SetLastError(MARK);
    row("event.named.a", CreateEventA(NULL, TRUE, FALSE, "sake-syncw"));
    event("event.wide", TRUE, TRUE, WIDE);
    event("event.wide.again", TRUE, FALSE, WIDE);
    event("event.slash", TRUE, TRUE, SLASH);
    semaphore("semaphore.on_event", 1, 1, NAME);
    semaphore("semaphore.mono", 0, 0x7FFFFFFF, NULL);
    semaphore("semaphore.unity", 0, 0x40, NULL);
    handle = semaphore("semaphore.one", 1, 1, NULL);
    SetLastError(MARK);
    line("release", (DWORD)ReleaseSemaphore(handle, 1, &previous));
    line("release.error", GetLastError());
    line("release.previous", (DWORD)previous);
    semaphore("semaphore.over", 2, 1, NULL);
    semaphore("semaphore.zero", 0, 0, NULL);
    semaphore("semaphore.negative", -1, 1, NULL);
    semaphore("semaphore.named", 3, 5, WIDE);
    semaphore("semaphore.named.empty", 3, 5, EMPTY);
    CloseHandle(first);
    put("syncw: exit\r\n");
    ExitProcess(42);
}
