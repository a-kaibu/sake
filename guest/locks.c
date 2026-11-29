/*
 * msvcrt の中の錠の縦断シナリオ (msvcrt.dll の _lock・_unlock):
 *
 * - _lock は同じスレッドから重ねて取れ、_unlock で同じ回数だけ外す。
 * - 錠の番号 0 から 35 (Windows の msvcrt の錠の全て。36 からは落ちる) のそれぞれを取ったまま、別の
 *   スレッドに msvcrt の関数を呼ばせ、100 ミリ秒の間に戻らなかった (その番号の錠を待った) 番号を書く。
 *   同じ番号の _lock、malloc、_onexit、getenv、
 *   stderr の fflush、全ての流れの fflush (NULL)、setlocale を調べる。
 *
 * 全て stdout に書き、最後に fflush する。
 * sake では sake の msvcrt.dll、Windows 実機では OS の msvcrt.dll を使い、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "crt.h"

#define TOTAL_LOCKS 36

static int held;
static int operation;
static HANDLE finished;

static int __cdecl nothing(void) {
    return 0;
}

static DWORD WINAPI probe(LPVOID parameter) {
    (void)parameter;
    switch (operation) {
    case 0:
        _lock(held);
        _unlock(held);
        break;
    case 1:
        free(malloc(16));
        break;
    case 2:
        _onexit(nothing);
        break;
    case 3:
        getenv("PATH");
        break;
    case 4:
        fflush(stderr);
        break;
    case 5:
        fflush(NULL);
        break;
    default:
        setlocale(LC_ALL, "C");
        break;
    }
    SetEvent(finished);
    return 0;
}

static const char *const names[] = {"same", "malloc", "onexit", "getenv", "fflush.stderr", "fflush.all", "setlocale"};

static void waits(int which) {
    int number;
    fprintf(stdout, "waits.%s=[", names[which]);
    for (number = 0; number < TOTAL_LOCKS; number++) {
        HANDLE thread;
        DWORD waited;
        held = number;
        operation = which;
        finished = CreateEventA(NULL, TRUE, FALSE, NULL);
        _lock(number);
        thread = CreateThread(NULL, 0, probe, NULL, 0, NULL);
        waited = WaitForSingleObject(finished, 100);
        _unlock(number);
        WaitForSingleObject(thread, INFINITE);
        CloseHandle(thread);
        CloseHandle(finished);
        if (waited != WAIT_OBJECT_0) {
            fprintf(stdout, " %d", number);
            /* 途中で止まっても、そこまでの番号が残る。 */
            fflush(stdout);
        }
    }
    fprintf(stdout, " ]\n");
}

void entry(void) {
    int which;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    fprintf(stdout, "locks: start\n");
    _lock(3);
    _lock(3);
    _unlock(3);
    _unlock(3);
    fprintf(stdout, "recursive=ok\n");
    fflush(stdout);
    for (which = 0; which < (int)(sizeof(names) / sizeof(names[0])); which++) {
        waits(which);
        fflush(stdout);
    }
    fprintf(stdout, "locks: done\n");
    fflush(stdout);
    ExitProcess(42);
}
