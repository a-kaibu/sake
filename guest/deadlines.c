/*
 * 期限の処理の順序の試験のゲスト (sake の決定性の試験。Windows 実機の golden は持たない: 結果が
 * 実機の計算の速さで変わるため)。
 *
 * 主のスレッドは、短く眠るスレッド (Sleep(10)) と、イベントを期限つきで待つスレッド (20 ミリ秒) を
 * 作り、待つスレッドが待ちに入る直前まで待ってから、二つの期限を越える量を計算し、その後で
 * イベントを立てる。イベントを立てた時点で待ちの期限は過ぎているので、待ちの結果は WAIT_TIMEOUT
 * でなければならない。sake は、kome が期限を何件ずつ処理するか (Limits::advance_batch) によらず
 * 同じ結果・命令の数・時刻を出す (レビュー ada52fb7 §1 P1)。
 *
 * sake は API を呼ぶたびには時計を読まず、65536 命令 (crates/sake/src/run.rs の CLOCK_STEPS) ごとに読む。
 * 計算はその数を越える量にして、イベントを立てる前に時計を読み、過ぎた期限を処理させる。
 */
#include "out.h"

IMPORT void WINAPI Sleep(DWORD milliseconds);

#define ROUNDS 40000u

static HANDLE event;
static HANDLE ready;
static DWORD waited = 0xffffffffu;
static volatile DWORD sum;

static DWORD WINAPI sleeper(LPVOID parameter) {
    (void)parameter;
    Sleep(10);
    return 0;
}

static DWORD WINAPI waiter(LPVOID parameter) {
    (void)parameter;
    SetEvent(ready);
    waited = WaitForSingleObject(event, 20);
    return 0;
}

void entry(void) {
    HANDLE threads[2];
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    event = CreateEventA(NULL, TRUE, FALSE, NULL);
    ready = CreateEventA(NULL, TRUE, FALSE, NULL);
    threads[0] = CreateThread(NULL, 0, sleeper, NULL, 0, NULL);
    threads[1] = CreateThread(NULL, 0, waiter, NULL, 0, NULL);
    WaitForSingleObject(ready, INFINITE);
    for (i = 0; i < ROUNDS; i++) {
        sum = sum + i;
    }
    SetEvent(event);
    WaitForSingleObject(threads[0], INFINITE);
    WaitForSingleObject(threads[1], INFINITE);
    line("waited", waited);
    CloseHandle(threads[0]);
    CloseHandle(threads[1]);
    CloseHandle(event);
    CloseHandle(ready);
    ExitProcess(0);
}
