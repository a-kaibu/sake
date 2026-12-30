/*
 * マルチメディアの時計の縦断シナリオ (winmm の timeGetTime・timeBeginPeriod・timeEndPeriod・
 * timeSetEvent・timeKillEvent):
 *
 * - timeGetTime は戻らず、待った後の差は待った長さ以上。
 * - 分解能の要求: 範囲の内と外、要求した数だけの取り消しと、要求の無い取り消し。
 * - 範囲の外の期限の timeSetEvent と、分解能を見ないこと。無い時計の timeKillEvent。
 * - 一度だけの時計: 手続きは時計のスレッド (主のスレッドでない) で、時計の番号・メッセージ 0・渡した
 *   値・0・0 を受け取る。手続きの中で作った時計も期限の後に呼ばれる。呼ばれた後の timeKillEvent。
 * - 周期の時計: 同じ時計のスレッドで繰り返し呼ばれ、手続きの中で自分を消すと止まる。
 *
 * 時計の番号とスレッドの番号は実行のたびに変わるので、等しいかどうかを書く。
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned int UINT;
/* DWORD_PTR (番地の幅の整数)。 */
typedef __SIZE_TYPE__ WORD_PTR;
/* 手続きへ渡す値。x64 では上の 32 ビットにも値を入れて、8 バイトのまま届くことを確かめる。 */
#ifdef _WIN64
#define USER_VALUE ((WORD_PTR)0x76543210u << 32 | 0x1234ABCDu)
#else
#define USER_VALUE ((WORD_PTR)0x1234ABCDu)
#endif
typedef void(WINAPI *TIMECALLBACK)(UINT id, UINT msg, WORD_PTR user, WORD_PTR dw1, WORD_PTR dw2);
IMPORT DWORD WINAPI timeGetTime(void);
IMPORT UINT WINAPI timeBeginPeriod(UINT period);
IMPORT UINT WINAPI timeEndPeriod(UINT period);
IMPORT UINT WINAPI timeSetEvent(UINT delay, UINT resolution, TIMECALLBACK callback, WORD_PTR user, UINT flags);
IMPORT UINT WINAPI timeKillEvent(UINT id);
IMPORT DWORD WINAPI GetCurrentThreadId(void);

#define TIME_ONESHOT 0u
#define TIME_PERIODIC 1u
#define ONESHOT_DELAY 30u
#define PERIOD 10u
#define ROUNDS 3u

static HANDLE fired;
static HANDLE chained_fired;
static HANDLE stopped;
static volatile UINT oneshot_id;
static volatile UINT got_id;
static UINT got_msg;
static WORD_PTR got_user;
static WORD_PTR got_dw1;
static WORD_PTR got_dw2;
static DWORD oneshot_thread;
static volatile UINT chained_id;
static UINT chained_got;
static WORD_PTR chained_user;
static DWORD chained_thread;
static volatile UINT periodic_id;
static volatile DWORD rounds;
static DWORD periodic_thread;
static DWORD periodic_same;
static UINT self_kill;
static UINT self_kill_again;

static void WINAPI chained(UINT id, UINT msg, WORD_PTR user, WORD_PTR dw1, WORD_PTR dw2) {
    (void)msg;
    (void)dw1;
    (void)dw2;
    chained_got = id;
    chained_user = user;
    chained_thread = GetCurrentThreadId();
    SetEvent(chained_fired);
}

static void WINAPI oneshot(UINT id, UINT msg, WORD_PTR user, WORD_PTR dw1, WORD_PTR dw2) {
    got_id = id;
    got_msg = msg;
    got_user = user;
    got_dw1 = dw1;
    got_dw2 = dw2;
    oneshot_thread = GetCurrentThreadId();
    chained_id = timeSetEvent(PERIOD, 0, chained, 0x5A5Au, TIME_ONESHOT);
    SetEvent(fired);
}

static void WINAPI periodic(UINT id, UINT msg, WORD_PTR user, WORD_PTR dw1, WORD_PTR dw2) {
    DWORD now = GetCurrentThreadId();
    (void)msg;
    (void)user;
    (void)dw1;
    (void)dw2;
    if (rounds == 0) {
        periodic_thread = now;
        periodic_same = 1;
    } else if (now != periodic_thread) {
        periodic_same = 0;
    }
    rounds = rounds + 1;
    if (rounds == ROUNDS) {
        self_kill = timeKillEvent(id);
        self_kill_again = timeKillEvent(id);
        SetEvent(stopped);
    }
}

static void ticks(void) {
    DWORD first = timeGetTime();
    DWORD second = timeGetTime();
    line("clock.forward", second - first < 0x80000000u);
}

static void periods(void) {
    line("begin.1", timeBeginPeriod(1));
    line("begin.1.again", timeBeginPeriod(1));
    line("begin.0", timeBeginPeriod(0));
    line("end.0", timeEndPeriod(0));
    line("end.1", timeEndPeriod(1));
    line("end.1.again", timeEndPeriod(1));
    line("end.1.none", timeEndPeriod(1));
    line("end.7.none", timeEndPeriod(7));
    line("kill.0.first", timeKillEvent(0));
}

static void refused(void) {
    UINT coarse;
    line("set.delay0", timeSetEvent(0, 0, chained, 0, TIME_ONESHOT) != 0);
    line("set.delay_large", timeSetEvent(1000001u, 0, chained, 0, TIME_ONESHOT) != 0);
    coarse = timeSetEvent(1000u, 0xFFFFFFFFu, chained, 0, TIME_ONESHOT);
    line("set.resolution_large", coarse != 0);
    line("kill.resolution_large", timeKillEvent(coarse));
    line("kill.0", timeKillEvent(0));
    line("kill.bogus", timeKillEvent(0x7FFF1234u));
}

static void once(void) {
    DWORD start = timeGetTime();
    DWORD elapsed;
    oneshot_id = timeSetEvent(ONESHOT_DELAY, 1, oneshot, USER_VALUE, TIME_ONESHOT);
    line("oneshot.id", oneshot_id != 0);
    line("oneshot.wait", WaitForSingleObject(fired, 5000));
    elapsed = timeGetTime() - start;
    line("oneshot.elapsed", elapsed + 2u >= ONESHOT_DELAY);
    line("oneshot.got_id", got_id == oneshot_id);
    line("oneshot.msg", got_msg);
    line("oneshot.user", (DWORD)got_user);
    line("oneshot.user.whole", got_user == USER_VALUE);
    line("oneshot.dw1", (DWORD)got_dw1);
    line("oneshot.dw2", (DWORD)got_dw2);
    line("oneshot.other_thread", oneshot_thread != GetCurrentThreadId());
    line("chained.id", chained_id != 0 && chained_id != oneshot_id);
    line("chained.wait", WaitForSingleObject(chained_fired, 5000));
    line("chained.got_id", chained_got == chained_id);
    line("chained.user", (DWORD)chained_user);
    line("chained.same_thread", chained_thread == oneshot_thread);
    line("oneshot.kill.after", timeKillEvent(oneshot_id));
}

static void repeat(void) {
    periodic_id = timeSetEvent(PERIOD, 0, periodic, 0, TIME_PERIODIC);
    line("periodic.id", periodic_id != 0 && periodic_id != oneshot_id && periodic_id != chained_id);
    line("periodic.wait", WaitForSingleObject(stopped, 5000));
    line("periodic.self_kill", self_kill);
    line("periodic.self_kill.again", self_kill_again);
    line("periodic.kill.after", timeKillEvent(periodic_id));
    line("periodic.same_thread", periodic_same);
    line("periodic.timer_thread", periodic_thread == oneshot_thread);
    WaitForSingleObject(fired, 50);
    line("periodic.rounds", rounds);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("mmtimer: start\r\n");
    fired = CreateEventA(NULL, FALSE, FALSE, NULL);
    chained_fired = CreateEventA(NULL, FALSE, FALSE, NULL);
    stopped = CreateEventA(NULL, FALSE, FALSE, NULL);
    ticks();
    periods();
    refused();
    once();
    repeat();
    put("mmtimer: exit\r\n");
    ExitProcess(42);
}
