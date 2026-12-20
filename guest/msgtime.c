/*
 * メッセージの時刻の時計: MSG の time と TIMERPROC の dwTime は GetTickCount の値。投函の前と取り出した後の
 * GetTickCount の間に入り (1 ミリ秒の時計のように先へ進まない)、TIMERPROC の dwTime は呼ばれた中の
 * GetTickCount より先にならない。時計の割り込みの格子の色々な位相で確かめるため、間に Sleep を挟んで繰り返す。
 * 行: <場合>.in_range=<範囲に入った回数>、<場合>.rounds=<回数>。
 */
#include "out.h"
#include "user.h"

IMPORT DWORD WINAPI GetTickCount(void);
IMPORT void WINAPI Sleep(DWORD ms);

#define ROUNDS 12u
#define WM_PROBE 0x0401u

static DWORD proc_time;
static DWORD proc_tick;
static DWORD proc_calls;

static void CALLBACK on_timer(HWND hwnd, UINT msg, UINT_PTR id, DWORD time) {
    (void)hwnd;
    (void)msg;
    (void)id;
    if (proc_calls == 0) {
        proc_time = time;
        proc_tick = GetTickCount();
    }
    proc_calls++;
}

/* `value` が `first` から `last` の間 (32 ビットで回る) にあるか。 */
static DWORD within(DWORD value, DWORD first, DWORD last) {
    return (DWORD)(value - first) <= (DWORD)(last - first);
}

void entry(void) {
    MSG m;
    DWORD round;
    DWORD posted = 0;
    DWORD timer_message = 0;
    DWORD timer_proc = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("msgtime: start\r\n");
    for (round = 0; round < ROUNDS; round++) {
        DWORD before = GetTickCount();
        DWORD after;
        PostMessageA(NULL, WM_PROBE, round, 0);
        GetMessageA(&m, NULL, 0, 0);
        after = GetTickCount();
        posted += m.message == WM_PROBE && within(m.time, before, after);
        Sleep(3u + round * 5u);
    }
    line("post.in_range", posted);
    line("post.rounds", ROUNDS);
    for (round = 0; round < ROUNDS; round++) {
        DWORD before = GetTickCount();
        DWORD after;
        DWORD message_time = 0;
        UINT_PTR id;
        proc_calls = 0;
        id = SetTimer(NULL, 0, 10u + round * 3u, on_timer);
        while (proc_calls == 0) {
            GetMessageA(&m, NULL, 0, 0);
            if (m.message == WM_TIMER) {
                message_time = m.time;
            }
            DispatchMessageA(&m);
        }
        after = GetTickCount();
        KillTimer(NULL, id);
        timer_message += within(message_time, before, after);
        timer_proc += within(proc_time, before, proc_tick);
    }
    line("timer.message.in_range", timer_message);
    line("timer.proc.in_range", timer_proc);
    line("timer.rounds", ROUNDS);
    put("msgtime: exit\r\n");
    ExitProcess(42);
}
