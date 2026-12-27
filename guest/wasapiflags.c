#include "wasapi.h"
/*
 * IAudioClient::Initialize の旗・周期・長さ・セッションの受け方と、知らせのイベント (AUDCLNT_STREAMFLAGS_EVENTCALLBACK)。
 * 共有モードの出力の終端で、混ぜる形式は 48000 Hz・2 チャンネル・32 ビットの浮動小数点。
 */

IMPORT HANDLE WINAPI CreateEventA(void *attributes, BOOL manual, BOOL initial, const char *name);
IMPORT DWORD WINAPI WaitForSingleObject(HANDLE handle, DWORD milliseconds);
IMPORT BOOL WINAPI ResetEvent(HANDLE event);
IMPORT DWORD WINAPI GetTickCount(void);
IMPORT BOOL WINAPI CloseHandle(HANDLE handle);

typedef DWORD(WINAPI *SET_HANDLE)(void *object, HANDLE handle);
typedef DWORD(WINAPI *PICK_BLOCK)(void *object, DWORD frames, void **out);

static const GUID SESSION = {0x11223344u, 0x5566, 0x7788, {1, 2, 3, 4, 5, 6, 7, 8}};
static FORMAT *mix;

static void prepare(const char *name, DWORD flags, long long length, long long period, const GUID *session) {
    void *client = speaker();
    DWORD words[2] = {0x55, 0x66};
    put(name);
    put(" flags=");
    put_hex(flags);
    put(" period=");
    put_hex((DWORD)period);
    put("\r\n");
    line("  initialize", SLOT(INITIALIZE, client, CLIENT_INITIALIZE)(client, 0, flags, length, period, mix, session));
    if (SLOT(WORD_OUT, client, CLIENT_GET_BUFFER_SIZE)(client, words) == 0) {
        line("  size", words[0]);
    }
    release(client);
    SetLastError(1234u);
}

/* 鳴っている間は 10 ミリ秒ごと、止めた直後は約 400 ミリ秒だけ知らせが続く。回数は幅で見る。 */
static void count(const char *name, HANDLE event) {
    DWORD i, signaled = 0, started, elapsed;
    started = GetTickCount();
    for (i = 0; i < 50; i++) {
        signaled += WaitForSingleObject(event, 100) == 0;
    }
    elapsed = GetTickCount() - started;
    put(name);
    put("\r\n");
    line("  every", signaled == 50);
    line("  tail", signaled >= 30 && signaled <= 45);
    line("  none", signaled == 0);
    line("  periodic", elapsed >= 400 && elapsed < 600);
}

static void *evented(HANDLE event) {
    void *client = speaker();
    SLOT(INITIALIZE, client, CLIENT_INITIALIZE)(client, 0, 0x40000, 400000, 0, mix, NULL);
    if (event != NULL) {
        SLOT(SET_HANDLE, client, CLIENT_SET_EVENT_HANDLE)(client, event);
    }
    SetLastError(1234u);
    return client;
}

static void handles(const char *name, DWORD flags) {
    void *client = speaker();
    HANDLE event = CreateEventA(NULL, FALSE, FALSE, NULL), other = CreateEventA(NULL, FALSE, FALSE, NULL);
    put(name);
    put("\r\n");
    line("  early", SLOT(SET_HANDLE, client, CLIENT_SET_EVENT_HANDLE)(client, event));
    line("  initialize", SLOT(INITIALIZE, client, CLIENT_INITIALIZE)(client, 0, flags, 400000, 0, mix, NULL));
    line("  wait.before", WaitForSingleObject(event, 50));
    line("  start.unset", SLOT(PLAIN, client, CLIENT_START)(client));
    line("  stop.unset", SLOT(PLAIN, client, CLIENT_STOP)(client));
    line("  null", SLOT(SET_HANDLE, client, CLIENT_SET_EVENT_HANDLE)(client, NULL));
    line("  set", SLOT(SET_HANDLE, client, CLIENT_SET_EVENT_HANDLE)(client, event));
    line("  again", SLOT(SET_HANDLE, client, CLIENT_SET_EVENT_HANDLE)(client, event));
    line("  other", SLOT(SET_HANDLE, client, CLIENT_SET_EVENT_HANDLE)(client, other));
    line("  wait.set", WaitForSingleObject(event, 50));
    release(client);
    SetLastError(1234u);
}

void entry(void) {
    static const DWORD FLAGS[] = {0, 1, 2, 4, 0x10, 0x100, 0x8000, 0x10000, 0x40000, 0x80000, 0x200000, 0x400000, 0x800000,
        0x01000000, 0x02000000, 0x04000000, 0x08000000, 0x10000000, 0x20000000, 0x40000000, 0x80000000u, 0x88000000u, 0x000C0000, 0x880C0000u, 0x90000000u, 0x70000000};
    static const DWORD PERIODS[] = {1, 30000, 100000, 101587, 400000, 10000000};
    static const DWORD LENGTHS[] = {30000001, 40000000, 100000000};
    void *client, *second, *render = NULL, *block = NULL;
    HANDLE event, other;
    DWORD i, size = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("wasapiflags: start\r\n");
    line("initialize", CoInitialize(NULL));
    client = speaker();
    answer("mix", SLOT(WORD_OUT, client, CLIENT_GET_MIX_FORMAT)(client, &mix));
    release(client);
    for (i = 0; i < sizeof FLAGS / sizeof FLAGS[0]; i++) {
        prepare("flags", FLAGS[i], 400000, 0, NULL);
    }
    for (i = 0; i < sizeof PERIODS / sizeof PERIODS[0]; i++) {
        prepare("period", 0, 400000, PERIODS[i], NULL);
        prepare("period", 0x40000, 400000, PERIODS[i], NULL);
    }
    for (i = 0; i < sizeof LENGTHS / sizeof LENGTHS[0]; i++) {
        line("length", LENGTHS[i]);
        prepare("long", 0, LENGTHS[i], 0, NULL);
    }
    prepare("negative", 0, -1, 0, NULL);
    prepare("evented.zero", 0x40000, 0, 0, NULL);
    prepare("session", 0, 400000, 0, &SESSION);
    handles("events", 0x40000);
    handles("events.none", 0);

    event = CreateEventA(NULL, FALSE, FALSE, NULL);
    other = CreateEventA(NULL, FALSE, FALSE, NULL);
    client = evented(event);
    line("invalid", SLOT(SET_HANDLE, client, CLIENT_SET_EVENT_HANDLE)(client, (HANDLE)0x1234));
    count("before", event);
    line("stop.before", SLOT(PLAIN, client, CLIENT_STOP)(client));
    count("after.stop.before", event);
    line("reset.before", SLOT(PLAIN, client, CLIENT_RESET)(client));
    line("service", SLOT(QUERY, client, CLIENT_GET_SERVICE)(client, &IID_RENDER, &render));
    line("size", SLOT(WORD_OUT, client, CLIENT_GET_BUFFER_SIZE)(client, &size));
    line("start", SLOT(PLAIN, client, CLIENT_START)(client));
    count("running", event);
    line("get", SLOT(PICK_BLOCK, render, RENDER_GET_BUFFER)(render, size, &block));
    line("put", SLOT(RELEASED, render, RENDER_RELEASE_BUFFER)(render, size, 2));
    count("filled", event);
    line("start.twice", SLOT(PLAIN, client, CLIENT_START)(client));
    line("stop", SLOT(PLAIN, client, CLIENT_STOP)(client));
    count("stopped", event);
    line("reset", SLOT(PLAIN, client, CLIENT_RESET)(client));
    count("reset", event);
    line("stop.again", SLOT(PLAIN, client, CLIENT_STOP)(client));
    release(render);
    line("release", release(client));
    ResetEvent(event);
    count("released", event);
    client = evented((HANDLE)0x1234);
    line("bad.start", SLOT(PLAIN, client, CLIENT_START)(client));
    line("bad.set", SLOT(SET_HANDLE, client, CLIENT_SET_EVENT_HANDLE)(client, event));
    line("bad.release", release(client));
    client = evented(event);
    second = evented(other);
    SLOT(PLAIN, client, CLIENT_START)(client);
    count("first.running", event);
    count("second.idle", other);
    SLOT(PLAIN, second, CLIENT_START)(second);
    SLOT(PLAIN, client, CLIENT_STOP)(client);
    count("second.running", other);
    release(second);
    release(client);
    client = evented(event);
    SLOT(PLAIN, client, CLIENT_START)(client);
    CloseHandle(event);
    Sleep(50);
    line("closed.padding", SLOT(WORD_OUT, client, CLIENT_GET_CURRENT_PADDING)(client, &size));
    line("closed.stop", SLOT(PLAIN, client, CLIENT_STOP)(client));
    release(client);
    /* 断る旗の組の順と、10 秒より長い区画と 1 秒より長い周期。 */
    {
        static const DWORD COMBINED[] = {8, 0x20, 0x200, 0x4000, 0x20000, 0x100000, 0x10001, 0x10002, 0x410000, 0x810000, 0x400008, 0x800200,
            0x9, 0x1001, 0x1020000, 0x8000001, 0x8000008, 0x88000001u, 0x88010000u, 0x410001, 0x10009, 0x1020001, 0xFFFFFFFFu, 0x7FFFFFFF};
        static const long long LONG[] = {100000001, 200000000, 3000000000ll, 10000000000ll, 112000000000ll, 8949000000000ll, 0x4000000000000000ll};
        static const long long WAITS[] = {10000001, 1000000000, 0x7FFFFFFFFFFFFFFFll, -1};
        for (i = 0; i < sizeof COMBINED / sizeof COMBINED[0]; i++) {
            prepare("combined", COMBINED[i], 400000, 0, NULL);
        }
        for (i = 0; i < sizeof LONG / sizeof LONG[0]; i++) {
            line("length.high", (DWORD)(LONG[i] >> 32));
            line("length.low", (DWORD)LONG[i]);
            prepare("longer", 0, LONG[i], 0, NULL);
        }
        line("convert.short", 0);
        prepare("converted", 0x80000000u, 200000000, 0, NULL);
        prepare("converted", 0x80000000u, 8949000000000ll, 0, NULL);
        for (i = 0; i < sizeof WAITS / sizeof WAITS[0]; i++) {
            line("wait.high", (DWORD)(WAITS[i] >> 32));
            prepare("longperiod", 0, 400000, WAITS[i], NULL);
            prepare("longperiod", 0x40000, 400000, WAITS[i], NULL);
        }
    }
    CoTaskMemFree(mix);
    CoUninitialize();
    put("wasapiflags: end\r\n");
    ExitProcess(42);
}
