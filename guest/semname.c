/*
 * 名前つきのセマフォの縦断シナリオ (kernel32 の CreateSemaphoreA・OpenSemaphoreA・ReleaseSemaphore)。古い体験版は
 * 二重起動を防ぐために、題名の名前のセマフォ (初めの数 0、最大 1) を作る。
 *
 * - first: 新しい名前で作った答えが NULL か、最後のエラー (前に 1234 にする)。
 * - again: 同じ名前で (初めの数と最大を変えて) 作った答えと最後のエラー。
 * - open: OpenSemaphoreA(SEMAPHORE_ALL_ACCESS) の答えと最後のエラー。open_missing: 無い名前を開く。
 * - release_*: 作ったハンドルと開いたハンドルで ReleaseSemaphore した答え・前の数・最後のエラー (最大 1 を越すと失敗)。
 * - mutex_name: 同じ名前のミューテックスを作る答えと最後のエラー。
 * - reborn: 全て閉じた後でもう一度作った答えと最後のエラー。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT HANDLE WINAPI CreateSemaphoreA(LPVOID security, LONG initial, LONG maximum, LPCSTR name);
IMPORT HANDLE WINAPI OpenSemaphoreA(DWORD access, BOOL inherit, LPCSTR name);
IMPORT BOOL WINAPI ReleaseSemaphore(HANDLE semaphore, LONG count, LONG *previous);
IMPORT HANDLE WINAPI CreateMutexA(LPVOID security, BOOL owner, LPCSTR name);

#define MARK 1234u
#define NAME "SakeSemaphoreName"

static void row(const char *name, DWORD value, DWORD error) {
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void release(const char *name, HANDLE semaphore) {
    LONG previous = 0x5A5A;
    BOOL ok;
    SetLastError(MARK);
    ok = ReleaseSemaphore(semaphore, 1, &previous);
    put(name);
    put("=");
    put_hex(ok);
    put(" previous=");
    put_hex((DWORD)previous);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

void entry(void) {
    HANDLE first, again, opened, missing, mutex, reborn;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("semname: start\r\n");
    SetLastError(MARK);
    first = CreateSemaphoreA(NULL, 0, 1, NAME);
    row("first", first == NULL, GetLastError());
    SetLastError(MARK);
    again = CreateSemaphoreA(NULL, 1, 5, NAME);
    row("again", again == NULL, GetLastError());
    SetLastError(MARK);
    opened = OpenSemaphoreA(0x1F0003u, FALSE, NAME);
    row("open", opened == NULL, GetLastError());
    SetLastError(MARK);
    missing = OpenSemaphoreA(0x1F0003u, FALSE, "SakeSemaphoreMissing");
    row("open_missing", missing == NULL, GetLastError());
    release("release_first", first);
    release("release_again", again);
    release("release_opened", opened);
    SetLastError(MARK);
    mutex = CreateMutexA(NULL, FALSE, NAME);
    row("mutex_name", mutex == NULL, GetLastError());
    CloseHandle(first);
    CloseHandle(again);
    CloseHandle(opened);
    SetLastError(MARK);
    reborn = CreateSemaphoreA(NULL, 0, 1, NAME);
    row("reborn", reborn == NULL, GetLastError());
    release("release_reborn", reborn);
    CloseHandle(reborn);
    put("semname: exit\r\n");
    ExitProcess(42);
}
