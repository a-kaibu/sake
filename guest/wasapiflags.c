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

static const GUID SESSION = {0x11223344u, 0x5566, 0x7788, {1, 2, 3, 4, 5, 6, 7, 8}};
static FORMAT *mix;

static void mixed(FORMAT *to) {
    volatile unsigned char *target = (volatile unsigned char *)to;
    DWORD i;
    for (i = 0; i < sizeof *to; i++) {
        target[i] = ((const unsigned char *)mix)[i];
    }
}

static void prepare(const char *name, DWORD flags, long long length, long long period, const FORMAT *wanted, const GUID *session) {
    void *client = speaker();
    DWORD words[2] = {0x55, 0x66};
    put(name);
    put(" flags=");
    put_hex(flags);
    put("\r\n");
    line("  initialize", SLOT(INITIALIZE, client, CLIENT_INITIALIZE)(client, 0, flags, length, period, wanted, session));
    if (SLOT(WORD_OUT, client, CLIENT_GET_BUFFER_SIZE)(client, words) == 0) {
        void *service = NULL;
        line("  size", words[0]);
        line("  latency", SLOT(WORD_OUT, client, CLIENT_GET_STREAM_LATENCY)(client, words));
        line("  low", words[0]);
        line("  high", words[1]);
        line("  padding", SLOT(WORD_OUT, client, CLIENT_GET_CURRENT_PADDING)(client, words));
        line("  word", words[0]);
        line("  render", SLOT(QUERY, client, CLIENT_GET_SERVICE)(client, &IID_RENDER, &service));
        if (service != NULL) {
            release(service);
        }
    }
    release(client);
    SetLastError(1234u);
}

static void events(const char *name, DWORD flags) {
    void *client = speaker(), *render = NULL, *block = NULL;
    HANDLE event = CreateEventA(NULL, FALSE, FALSE, NULL), other = CreateEventA(NULL, FALSE, FALSE, NULL);
    DWORD padding = 0x55, size = 0, i, signaled = 0;
    put(name);
    put("\r\n");
    answer("  event.early", SLOT(SET_HANDLE, client, CLIENT_SET_EVENT_HANDLE)(client, event));
    line("  initialize", SLOT(INITIALIZE, client, CLIENT_INITIALIZE)(client, 0, flags, 400000, 0, mix, NULL));
    SetLastError(1234u);
    line("  set", SLOT(WORD_OUT, client, CLIENT_GET_BUFFER_SIZE)(client, &size));
    line("  size", size);
    line("  wait.before", WaitForSingleObject(event, 50));
    line("  start.unset", SLOT(PLAIN, client, CLIENT_START)(client));
    line("  stop.unset", SLOT(PLAIN, client, CLIENT_STOP)(client));
    line("  event.null", SLOT(SET_HANDLE, client, CLIENT_SET_EVENT_HANDLE)(client, NULL));
    line("  event.set", SLOT(SET_HANDLE, client, CLIENT_SET_EVENT_HANDLE)(client, event));
    line("  event.again", SLOT(SET_HANDLE, client, CLIENT_SET_EVENT_HANDLE)(client, event));
    line("  event.other", SLOT(SET_HANDLE, client, CLIENT_SET_EVENT_HANDLE)(client, other));
    line("  wait.set", WaitForSingleObject(event, 50));
    line("  wait.other", WaitForSingleObject(other, 0));
    line("  service", SLOT(QUERY, client, CLIENT_GET_SERVICE)(client, &IID_RENDER, &render));
    line("  start", SLOT(PLAIN, client, CLIENT_START)(client));
    for (i = 0; i < 5; i++) {
        signaled += WaitForSingleObject(event, 500) == 0;
    }
    line("  signaled.empty", signaled);
    line("  other", WaitForSingleObject(other, 0));
    /* 区画を満たしてある間も知らせるか。 */
    line("  get", SLOT(PICK_BLOCK, render, RENDER_GET_BUFFER)(render, size - 480, &block));
    line("  put", SLOT(RELEASED, render, RENDER_RELEASE_BUFFER)(render, size - 480, 2));
    ResetEvent(event);
    signaled = 0;
    for (i = 0; i < 3; i++) {
        signaled += WaitForSingleObject(event, 500) == 0;
    }
    line("  signaled.filled", signaled);
    line("  stop", SLOT(PLAIN, client, CLIENT_STOP)(client));
    Sleep(50);
    ResetEvent(event);
    line("  wait.stopped", WaitForSingleObject(event, 100));
    line("  reset", SLOT(PLAIN, client, CLIENT_RESET)(client));
    line("  wait.reset", WaitForSingleObject(event, 100));
    line("  start.again", SLOT(PLAIN, client, CLIENT_START)(client));
    line("  wait.again", WaitForSingleObject(event, 500));
    line("  padding", SLOT(WORD_OUT, client, CLIENT_GET_CURRENT_PADDING)(client, &padding));
    SLOT(PLAIN, client, CLIENT_STOP)(client);
    if (render != NULL) {
        release(render);
    }
    line("  release", release(client));
    SetLastError(1234u);
}

void entry(void) {
    static const DWORD FLAGS[] = {0, 2, 4, 0x10, 0x100, 0x8000, 0x10000, 0x20000, 0x40000, 0x80000, 0x100000, 0x200000, 0x400000, 0x800000,
        0x01000000, 0x02000000, 0x04000000, 0x08000000, 0x10000000, 0x20000000, 0x40000000, 0x80000000u, 0x88000000u, 0x000C0000, 0x880C0000u, 0x90000000u, 0x70000000};
    static const DWORD PERIODS[] = {1, 30000, 50000, 99999, 100000, 100001, 101587, 200000, 400000, 10000000};
    static const DWORD LENGTHS[] = {30000001, 40000000, 100000000};
    FORMAT other;
    void *client;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("wasapiflags: start\r\n");
    line("initialize", CoInitialize(NULL));
    client = speaker();
    answer("mix", SLOT(WORD_OUT, client, CLIENT_GET_MIX_FORMAT)(client, &mix));
    release(client);
    prepare("first", 0, 400000, 0, mix, NULL);
    for (i = 0; i < sizeof FLAGS / sizeof FLAGS[0]; i++) {
        prepare("flags", FLAGS[i], 400000, 0, mix, NULL);
    }
    for (i = 0; i < sizeof PERIODS / sizeof PERIODS[0]; i++) {
        line("period", PERIODS[i]);
        prepare("plain", 0, 400000, PERIODS[i], mix, NULL);
        prepare("evented", 0x40000, 400000, PERIODS[i], mix, NULL);
    }
    for (i = 0; i < sizeof LENGTHS / sizeof LENGTHS[0]; i++) {
        line("length", LENGTHS[i]);
        prepare("long", 0, LENGTHS[i], 0, mix, NULL);
    }
    line("length", 0xffffffffu);
    prepare("negative", 0, -1, 0, mix, NULL);
    prepare("evented.zero", 0x40000, 0, 0, mix, NULL);
    prepare("session", 0, 400000, 0, mix, &SESSION);
    prepare("session.again", 0, 400000, 0, mix, &SESSION);
    mixed(&other);
    other.rate = 44100;
    other.average = 44100 * other.align;
    prepare("rate", 0, 400000, 0, &other, NULL);
    prepare("rate.auto", 0x80000000u, 400000, 0, &other, NULL);
    prepare("rate.auto.quality", 0x88000000u, 400000, 0, &other, NULL);
    mixed(&other);
    other.channels = 1;
    other.mask = 4;
    other.align = 4;
    other.average = 48000 * 4;
    prepare("mono", 0, 400000, 0, &other, NULL);
    prepare("mono.auto", 0x80000000u, 400000, 0, &other, NULL);
    events("events", 0x40000);
    events("events.none", 0);
    CoTaskMemFree(mix);
    CoUninitialize();
    put("wasapiflags: end\r\n");
    ExitProcess(42);
}
