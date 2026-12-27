/*
 * timeSetEvent の、イベントで知らせる指定 (TIME_CALLBACK_EVENT_SET・PULSE) と、手続きが終わるまで待って消す指定
 * (TIME_KILL_SYNCHRONOUS)。
 */
#include "out.h"

typedef unsigned int UINT;
typedef void(WINAPI *TIMECALLBACK)(UINT id, UINT msg, DWORD user, DWORD dw1, DWORD dw2);
IMPORT UINT WINAPI timeSetEvent(UINT delay, UINT resolution, void *callback, DWORD user, UINT flags);
IMPORT UINT WINAPI timeKillEvent(UINT id);
IMPORT BOOL WINAPI PulseEvent(HANDLE event);
IMPORT BOOL WINAPI ResetEvent(HANDLE event);
IMPORT void WINAPI Sleep(DWORD milliseconds);
IMPORT HANDLE WINAPI CreateThread(void *attributes, DWORD stack, DWORD(WINAPI *start)(void *), void *argument, DWORD flags, DWORD *id);

#define PERIODIC 1u
#define SET 0x10u
#define PULSE 0x20u
#define SYNCHRONOUS 0x100u

static HANDLE event, entered, woke;
static volatile DWORD finished;
static DWORD inner_kill;

static void WINAPI slow(UINT id, UINT msg, DWORD user, DWORD dw1, DWORD dw2) {
    (void)id;
    (void)msg;
    (void)user;
    (void)dw1;
    (void)dw2;
    SetEvent(entered);
    Sleep(150);
    finished = 1;
}

static void WINAPI itself(UINT id, UINT msg, DWORD user, DWORD dw1, DWORD dw2) {
    (void)msg;
    (void)user;
    (void)dw1;
    (void)dw2;
    inner_kill = timeKillEvent(id);
    SetEvent(entered);
}

static DWORD WINAPI waiter(void *timeout) {
    DWORD result = WaitForSingleObject(event, (DWORD)timeout);
    SetEvent(woke);
    return result;
}

/* 一度だけの時計の後の、イベントの様子。 */
static void once(const char *name, DWORD flags, BOOL manual) {
    UINT id;
    event = CreateEventA(NULL, manual, FALSE, NULL);
    id = timeSetEvent(20, 0, event, 0, flags);
    put(name);
    put("\r\n");
    line("  id", id != 0);
    line("  wait", WaitForSingleObject(event, 300));
    line("  again", WaitForSingleObject(event, 60));
    line("  kill", timeKillEvent(id));
    CloseHandle(event);
}

/* 待っているスレッドの無いときと有るときの、知らせ。 */
static void waited(const char *name, DWORD flags, BOOL manual) {
    UINT id;
    HANDLE threads[2];
    DWORD i, code = 0, woken = 0;
    event = CreateEventA(NULL, manual, FALSE, NULL);
    woke = CreateEventA(NULL, FALSE, FALSE, NULL);
    for (i = 0; i < 2; i++) {
        threads[i] = CreateThread(NULL, 0, waiter, (void *)1000, 0, NULL);
    }
    Sleep(50);
    id = timeSetEvent(20, 0, event, 0, flags);
    Sleep(200);
    put(name);
    put("\r\n");
    line("  id", id != 0);
    for (i = 0; i < 2; i++) {
        woken += WaitForSingleObject(threads[i], 0) == 0;
    }
    line("  woken", woken);
    line("  left", WaitForSingleObject(event, 0));
    SetEvent(event);
    SetEvent(event);
    for (i = 0; i < 2; i++) {
        WaitForSingleObject(threads[i], 2000);
        GetExitCodeThread(threads[i], &code);
        CloseHandle(threads[i]);
    }
    CloseHandle(woke);
    CloseHandle(event);
}

static void periodic(const char *name, DWORD flags) {
    UINT id;
    DWORD count = 0, i;
    event = CreateEventA(NULL, FALSE, FALSE, NULL);
    id = timeSetEvent(20, 0, event, 0, flags | PERIODIC);
    put(name);
    put("\r\n");
    line("  id", id != 0);
    for (i = 0; i < 3; i++) {
        count += WaitForSingleObject(event, 300) == 0;
    }
    line("  waits", count);
    line("  kill", timeKillEvent(id));
    ResetEvent(event);
    line("  after", WaitForSingleObject(event, 80));
    CloseHandle(event);
}

static void flags_alone(DWORD flags) {
    UINT id;
    event = CreateEventA(NULL, TRUE, FALSE, NULL);
    id = timeSetEvent(20, 0, flags & (SET | PULSE) ? (void *)event : (void *)slow, 0, flags);
    put("flags ");
    put_hex(flags);
    put("\r\n");
    line("  id", id != 0);
    Sleep(250);
    line("  signaled", WaitForSingleObject(event, 0));
    line("  kill", timeKillEvent(id));
    CloseHandle(event);
}

static volatile DWORD calls;

static void WINAPI counted(UINT id, UINT msg, DWORD user, DWORD dw1, DWORD dw2) {
    (void)msg;
    (void)dw1;
    (void)dw2;
    calls = calls + 1;
    line("    args", id != 0 && user == 0x1234);
}

static void called(DWORD flags) {
    UINT id;
    calls = 0;
    id = timeSetEvent(20, 0, (void *)counted, 0x1234, flags);
    put("called ");
    put_hex(flags);
    put("\r\n");
    line("  id", id != 0);
    Sleep(110);
    line("  calls", calls == 0 ? 0 : calls == 1 ? 1 : 2);
    line("  kill", timeKillEvent(id));
}

static void handles(const char *name, HANDLE handle) {
    UINT id = timeSetEvent(20, 0, handle, 0, SET);
    put(name);
    put("\r\n");
    line("  id", id != 0);
    Sleep(80);
    line("  kill", timeKillEvent(id));
}

/* 手続きの実行中に、別のスレッドから消す。 */
static void during(const char *name, DWORD flags) {
    UINT id;
    finished = 0;
    entered = CreateEventA(NULL, FALSE, FALSE, NULL);
    id = timeSetEvent(20, 0, (void *)slow, 0, flags);
    WaitForSingleObject(entered, 1000);
    put(name);
    put("\r\n");
    line("  kill", timeKillEvent(id));
    line("  finished", finished);
    line("  again", timeKillEvent(id));
    Sleep(250);
    CloseHandle(entered);
}

static void inside(const char *name, DWORD flags) {
    UINT id;
    inner_kill = 0x55;
    entered = CreateEventA(NULL, FALSE, FALSE, NULL);
    id = timeSetEvent(20, 0, (void *)itself, 0, flags);
    WaitForSingleObject(entered, 1000);
    Sleep(80);
    put(name);
    put("\r\n");
    line("  inner", inner_kill);
    line("  outer", timeKillEvent(id));
    CloseHandle(entered);
}

void entry(void) {
    static const DWORD FLAGS[] = {0x2, 0x4, 0x8, 0x30, 0x31, 0x40, 0x80, 0x100, 0x101, 0x110, 0x121, 0x200};
    HANDLE closed;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("mmevent: start\r\n");
    once("set.auto", SET, FALSE);
    once("set.manual", SET, TRUE);
    once("pulse.auto", PULSE, FALSE);
    once("pulse.manual", PULSE, TRUE);
    waited("waited.set.auto", SET, FALSE);
    waited("waited.set.manual", SET, TRUE);
    waited("waited.pulse.auto", PULSE, FALSE);
    waited("waited.pulse.manual", PULSE, TRUE);
    periodic("periodic.set", SET);
    periodic("periodic.pulse", PULSE);
    periodic("periodic.set.synchronous", SET | SYNCHRONOUS);
    for (i = 0; i < sizeof FLAGS / sizeof FLAGS[0]; i++) {
        flags_alone(FLAGS[i]);
    }
    for (i = 0; i < 6; i++) {
        static const DWORD CALLED[] = {0x40, 0x41, 0x80, 0xc0, 0x140, 0x181};
        called(CALLED[i]);
    }
    waited("waited.both.auto", SET | PULSE, FALSE);
    waited("waited.both.manual", SET | PULSE, TRUE);
    once("both.auto", SET | PULSE, FALSE);
    once("both.manual", SET | PULSE, TRUE);
    periodic("periodic.both", SET | PULSE);
    once("set.wide", SET | 0x40, TRUE);
    once("pulse.wide", PULSE | 0x80, TRUE);
    for (i = 0; i < 8; i++) {
        static const DWORD OTHER[] = {0x400, 0x800, 0x1000, 0x10000, 0x80000000u, 0x12, 0x201, 0xffffffffu};
        flags_alone(OTHER[i]);
    }
    handles("null", NULL);
    handles("bogus", (HANDLE)0x1234);
    closed = CreateEventA(NULL, FALSE, FALSE, NULL);
    CloseHandle(closed);
    handles("closed", closed);
    handles("process", (HANDLE)-1);
    during("during.plain", 0);
    during("during.synchronous", SYNCHRONOUS);
    during("during.periodic", PERIODIC);
    during("during.periodic.synchronous", PERIODIC | SYNCHRONOUS);
    inside("inside.plain", PERIODIC);
    inside("inside.synchronous", PERIODIC | SYNCHRONOUS);
    put("mmevent: end\r\n");
    ExitProcess(42);
}
