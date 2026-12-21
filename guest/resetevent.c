/*
 * イベントの印を下ろす (kernel32 の ResetEvent) と SetEvent の最後のエラー:
 *
 * - 手動のイベント: 初めから立っていて待てる、下ろすと待ちは時間切れ、立て直すと待てる、二度下ろしても TRUE。
 * - 自動のイベント: 立てて下ろすと待ちは時間切れ。
 * - 閉じたハンドルと mutex の ResetEvent。
 *
 * 各行の前に最後のエラーを 1234 にし、関数の値と最後のエラーを書く。
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT HANDLE WINAPI CreateMutexA(LPVOID security, BOOL owned, LPCSTR name);
IMPORT BOOL WINAPI ResetEvent(HANDLE event);

#define MARK 1234u

static void row(const char *tag, DWORD value) {
    put(tag); put(" "); put_hex(value); put(" "); put_hex(GetLastError()); put("\r\n");
    SetLastError(MARK);
}

void entry(void) {
    HANDLE manual, automatic, closed, mutex;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    SetLastError(MARK);
    manual = CreateEventA(NULL, TRUE, TRUE, NULL);
    SetLastError(MARK);
    row("manual.wait", WaitForSingleObject(manual, 0));
    row("manual.wait.again", WaitForSingleObject(manual, 0));
    row("manual.reset", (DWORD)ResetEvent(manual));
    row("manual.wait.reset", WaitForSingleObject(manual, 0));
    row("manual.reset.again", (DWORD)ResetEvent(manual));
    row("manual.set", (DWORD)SetEvent(manual));
    row("manual.wait.set", WaitForSingleObject(manual, 0));
    automatic = CreateEventA(NULL, FALSE, FALSE, NULL);
    SetLastError(MARK);
    row("auto.set", (DWORD)SetEvent(automatic));
    row("auto.reset", (DWORD)ResetEvent(automatic));
    row("auto.wait", WaitForSingleObject(automatic, 0));
    row("auto.set.again", (DWORD)SetEvent(automatic));
    row("auto.wait.set", WaitForSingleObject(automatic, 0));
    row("auto.wait.consumed", WaitForSingleObject(automatic, 0));
    closed = CreateEventA(NULL, TRUE, FALSE, NULL);
    CloseHandle(closed);
    SetLastError(MARK);
    row("closed.reset", (DWORD)ResetEvent(closed));
    mutex = CreateMutexA(NULL, FALSE, NULL);
    SetLastError(MARK);
    row("mutex.reset", (DWORD)ResetEvent(mutex));
    CloseHandle(mutex);
    CloseHandle(manual);
    CloseHandle(automatic);
    ExitProcess(42);
}
