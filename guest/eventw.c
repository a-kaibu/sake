/*
 * イベントの UTF-16 版の縦断シナリオ (kernel32 の CreateEventW)。体験版 9e38 は音を鳴らすスレッドとの合図に、名前の無い
 * 手動と自動のイベントを CreateEventW で作る。
 *
 * - first・again: 新しい名前と同じ名前で作った答えが NULL か、最後のエラー (前に 1234 にする)。
 * - ansi: 同じ名前を CreateEventA で作った答え (名前の空間は A と W で同じか)。shared: それを合図すると W のハンドルが待てるか。
 * - mutex: ミューテックスの名前で作った答え。empty: 空の名前。null_name: 名前の無いイベント。
 * - auto・manual・unset: 自動と手動と、合図されていないイベントを 2 回ずつ待った答え。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT HANDLE WINAPI CreateEventW(LPVOID security, BOOL manual, BOOL initial, const unsigned short *name);
IMPORT HANDLE WINAPI CreateEventA(LPVOID security, BOOL manual, BOOL initial, LPCSTR name);
IMPORT HANDLE WINAPI CreateMutexW(LPVOID security, BOOL owner, const unsigned short *name);
IMPORT BOOL WINAPI SetEvent(HANDLE event);
IMPORT DWORD WINAPI WaitForSingleObject(HANDLE handle, DWORD milliseconds);

#define MARK 1234u

static const unsigned short NAME[] = {'S', 'a', 'k', 'e', 0x97F3, 'E', 'v', 'e', 'n', 't', 0};
static const unsigned short PLAIN[] = {'S', 'a', 'k', 'e', 'E', 'v', 'e', 'n', 't', 'W', 0};
static const unsigned short MUTEX[] = {'S', 'a', 'k', 'e', 'E', 'v', 'e', 'n', 't', 'M', 0};
static const unsigned short EMPTY[] = {0};

static void row(const char *name, DWORD value, DWORD error) {
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static HANDLE make(const char *name, BOOL manual, BOOL initial, const unsigned short *event) {
    HANDLE handle;
    SetLastError(MARK);
    handle = CreateEventW(NULL, manual, initial, event);
    row(name, handle == NULL, GetLastError());
    return handle;
}

static void waits(const char *name, HANDLE event) {
    DWORD first = WaitForSingleObject(event, 0);
    put(name);
    put("=");
    put_hex(first);
    put(",");
    put_hex(WaitForSingleObject(event, 0));
    put("\r\n");
}

void entry(void) {
    HANDLE plain, ansi;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("eventw: start\r\n");
    make("first", TRUE, FALSE, NAME);
    make("again", FALSE, TRUE, NAME);
    plain = make("plain", FALSE, FALSE, PLAIN);
    SetLastError(MARK);
    ansi = CreateEventA(NULL, TRUE, TRUE, "SakeEventW");
    row("ansi", ansi == NULL, GetLastError());
    waits("ansi.initial", plain);
    SetLastError(MARK);
    row("set", (DWORD)SetEvent(ansi), GetLastError());
    waits("shared", plain);
    SetLastError(MARK);
    row("mutex.made", CreateMutexW(NULL, FALSE, MUTEX) == NULL, GetLastError());
    make("mutex", FALSE, FALSE, MUTEX);
    make("empty", FALSE, FALSE, EMPTY);
    waits("auto", make("auto.made", FALSE, TRUE, NULL));
    waits("manual", make("manual.made", TRUE, TRUE, NULL));
    waits("unset", make("null_name", FALSE, FALSE, NULL));
    waits("nonzero", make("nonzero.made", 2, 2, NULL));
    put("eventw: exit\r\n");
    ExitProcess(42);
}
