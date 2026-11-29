#include "internal.h"

/* ---- msvcrt の中の錠 (_lock・_unlock) -------------------------------------------------------- */

/* msvcrt の錠の番号 (0 から 35。Windows の msvcrt は 36 からの番号で落ちる): 中の関数が同じ番号の
 * 錠を取るので、_lock で取った錠は同じ番号を使う関数を待たせる。どれも同じスレッドから重ねて取れる。 */
static CRITICAL_SECTION locks[TOTAL_LOCKS];

static void locks_start(void) {
    int i;
    for (i = 0; i < TOTAL_LOCKS; i++) {
        InitializeCriticalSection(&locks[i]);
    }
}

static void locks_end(void) {
    int i;
    for (i = 0; i < TOTAL_LOCKS; i++) {
        DeleteCriticalSection(&locks[i]);
    }
}

void lock_number(int number) {
    EnterCriticalSection(&locks[number]);
}

void unlock_number(int number) {
    LeaveCriticalSection(&locks[number]);
}

void _lock(int number) {
    if (number < 0 || number >= TOTAL_LOCKS) {
        CrtUnsupported("_lock", "範囲の外の錠の番号");
    }
    lock_number(number);
}

void _unlock(int number) {
    if (number < 0 || number >= TOTAL_LOCKS) {
        CrtUnsupported("_unlock", "範囲の外の錠の番号");
    }
    unlock_number(number);
}
