/*
 * API を呼ばずに時計だけを読んで回すゲスト (timeGetTime と GetTickCount)。実ゲームは次のコマまでの待ちを、時計を
 * 読んで回して作る。sake の kernelbase.dll は二つの時計を、互換層がスレッドを実行する前にスレッド環境へ置いた値で
 * 答える (crates/sake/src/win/userland.rs の show_clock) ので、置き直しを忘れると、回すだけのスレッドの時刻が止まるか、
 * スレッドの間で時刻が戻る。
 * 行: <場合>=<0 か 1>。時刻の値は実行ごとに変わるので書かない。
 */
#include "out.h"

IMPORT DWORD WINAPI GetTickCount(void);
IMPORT DWORD WINAPI timeGetTime(void);
IMPORT HANDLE WINAPI CreateThread(void *security, DWORD stack, DWORD(WINAPI *start)(void *), void *parameter, DWORD flags, DWORD *id);
IMPORT DWORD WINAPI WaitForSingleObject(HANDLE object, DWORD millis);

#define MARK 1234u
#define INFINITE 0xFFFFFFFFu
/* 回して待つ時間 (ミリ秒)。時計の割り込み (15.625 ミリ秒) を二つ含む。 */
#define SPIN_MILLISECONDS 40u
/* 二つのスレッドが番を渡し合う数。 */
#define TURNS 20u

/* 番 (偶数は初めのスレッド、奇数は後のスレッド) と、番を渡したスレッドが最後に読んだ時計。 */
static volatile DWORD turn;
static volatile DWORD last_time;
static volatile DWORD last_tick;
/* 前の番のスレッドの読んだ時計より戻った数。 */
static volatile DWORD backward;
/* 作られたスレッドが初めに読んだ時計が、作ったスレッドの読んだ時計より戻ったか。 */
static volatile DWORD fresh_backward;

/* 自分の番 (偶奇 `mine`) を待って時計を読み、相手へ渡す。 */
static void take_turns(DWORD mine) {
    while (turn < TURNS) {
        DWORD time;
        DWORD tick;
        if ((turn & 1u) != mine) {
            continue;
        }
        time = timeGetTime();
        tick = GetTickCount();
        if ((int)(time - last_time) < 0 || (int)(tick - last_tick) < 0) {
            backward++;
        }
        last_time = time;
        last_tick = tick;
        turn++;
    }
}

static DWORD WINAPI second(void *parameter) {
    DWORD time = timeGetTime();
    DWORD tick = GetTickCount();
    (void)parameter;
    fresh_backward = (int)(time - last_time) < 0 || (int)(tick - last_tick) < 0;
    take_turns(1);
    return 0;
}

void entry(void) {
    DWORD start;
    HANDLE thread;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    SetLastError(MARK);
    start = timeGetTime();
    while (timeGetTime() - start < SPIN_MILLISECONDS) {
    }
    line("time.error", GetLastError());
    start = GetTickCount();
    while (GetTickCount() - start < SPIN_MILLISECONDS) {
    }
    line("tick.error", GetLastError());
    last_time = timeGetTime();
    last_tick = GetTickCount();
    thread = CreateThread(NULL, 0, second, NULL, 0, NULL);
    line("thread", thread != NULL);
    take_turns(0);
    line("wait", WaitForSingleObject(thread, INFINITE));
    line("fresh.backward", fresh_backward);
    line("backward", backward);
    ExitProcess(42);
}
