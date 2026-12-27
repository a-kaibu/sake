#include "wasapi.h"
/*
 * IAudioClient::Initialize の旗・周期・長さ・セッションの受け方と、知らせのイベント (AUDCLNT_STREAMFLAGS_EVENTCALLBACK)。
 * 共有モードの出力の終端で、混ぜる形式は 48000 Hz・2 チャンネル・32 ビットの浮動小数点。
 */

IMPORT HANDLE WINAPI CreateEventA(void *attributes, BOOL manual, BOOL initial, const char *name);
IMPORT DWORD WINAPI WaitForSingleObject(HANDLE handle, DWORD milliseconds);
IMPORT BOOL WINAPI SetEvent(HANDLE event);
IMPORT BOOL WINAPI ResetEvent(HANDLE event);

typedef DWORD(WINAPI *SET_HANDLE)(void *object, HANDLE handle);
typedef DWORD(WINAPI *PICK_BLOCK)(void *object, DWORD frames, void **out);

IMPORT DWORD WINAPI GetTickCount(void);
IMPORT BOOL WINAPI CloseHandle(HANDLE handle);

static FORMAT *mix;

static void count(const char *name, HANDLE event) {
    DWORD i, signaled = 0, started, elapsed;
    started = GetTickCount();
    for (i = 0; i < 50; i++) {
        signaled += WaitForSingleObject(event, 100) == 0;
    }
    elapsed = GetTickCount() - started;
    put(name);
    put("\r\n");
    line("  signaled", signaled);
    line("  fast", elapsed < 300);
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

void entry(void) {
    void *client, *second;
    DWORD padding = 0;
    HANDLE event, other;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("wasapiflags: start\r\n");
    line("initialize", CoInitialize(NULL));
    client = speaker();
    answer("mix", SLOT(WORD_OUT, client, CLIENT_GET_MIX_FORMAT)(client, &mix));
    release(client);
    event = CreateEventA(NULL, FALSE, FALSE, NULL);
    other = CreateEventA(NULL, FALSE, FALSE, NULL);
    client = evented(event);
    line("invalid", SLOT(SET_HANDLE, client, CLIENT_SET_EVENT_HANDLE)(client, (HANDLE)0x1234));
    count("before", event);
    line("stop.before", SLOT(PLAIN, client, CLIENT_STOP)(client));
    count("after.stop.before", event);
    line("reset.before", SLOT(PLAIN, client, CLIENT_RESET)(client));
    count("after.reset.before", event);
    line("start", SLOT(PLAIN, client, CLIENT_START)(client));
    count("running", event);
    line("start.twice", SLOT(PLAIN, client, CLIENT_START)(client));
    line("stop", SLOT(PLAIN, client, CLIENT_STOP)(client));
    count("stopped", event);
    line("reset", SLOT(PLAIN, client, CLIENT_RESET)(client));
    count("reset", event);
    line("stop.again", SLOT(PLAIN, client, CLIENT_STOP)(client));
    count("stopped.again", event);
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
    line("closed.padding", SLOT(WORD_OUT, client, CLIENT_GET_CURRENT_PADDING)(client, &padding));
    line("closed.stop", SLOT(PLAIN, client, CLIENT_STOP)(client));
    release(client);
    CoUninitialize();
    put("wasapiflags: end\r\n");
    ExitProcess(42);
}
