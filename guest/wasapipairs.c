#include "wasapi.h"
/*
 * IAudioClient::Initialize の旗・周期・長さ・セッションの受け方と、知らせのイベント (AUDCLNT_STREAMFLAGS_EVENTCALLBACK)。
 * 共有モードの出力の終端で、混ぜる形式は 48000 Hz・2 チャンネル・32 ビットの浮動小数点。
 */

/* 旗の二つの組と、長さと周期の大きい値。 */
IMPORT HANDLE WINAPI CreateEventA(void *attributes, BOOL manual, BOOL initial, const char *name);
IMPORT DWORD WINAPI WaitForSingleObject(HANDLE handle, DWORD milliseconds);
IMPORT BOOL WINAPI ResetEvent(HANDLE event);
IMPORT DWORD WINAPI GetTickCount(void);
IMPORT BOOL WINAPI CloseHandle(HANDLE handle);

typedef DWORD(WINAPI *SET_HANDLE)(void *object, HANDLE handle);
typedef DWORD(WINAPI *PICK_BLOCK)(void *object, DWORD frames, void **out);

static const GUID SESSION = {0x11223344u, 0x5566, 0x7788, {1, 2, 3, 4, 5, 6, 7, 8}};
static FORMAT *mix;

static void pair(DWORD flags) {
    void *client = speaker();
    put_hex(flags);
    put(" ");
    put_hex(SLOT(INITIALIZE, client, CLIENT_INITIALIZE)(client, 0, flags, 400000, 0, mix, NULL));
    put("\r\n");
    release(client);
}

static __attribute__((unused)) void prepare(const char *name, DWORD flags, long long length, long long period, const GUID *session) {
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

void entry(void) {
    static const long long LENGTHS[] = {100000001, 200000000, 600000000, 3000000000ll, 10000000000ll, 36000000000ll, 21474836480ll, 0x7FFFFFFFFFFFFFFFll};
    static const long long PERIODS[] = {10000001, 20000000, 1000000000, 0x7FFFFFFFFFFFFFFFll, -1};
    void *client;
    DWORD i, j;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("wasapipairs: start\r\n");
    line("initialize", CoInitialize(NULL));
    client = speaker();
    answer("mix", SLOT(WORD_OUT, client, CLIENT_GET_MIX_FORMAT)(client, &mix));
    release(client);
    for (i = 0; i < 32; i++) {
        pair(1u << i);
        for (j = i + 1; j < 32; j++) {
            pair((1u << i) | (1u << j));
        }
    }
    pair(0xFFFFFFFFu);
    pair(0x7FFFFFFFu);
    for (i = 0; i < sizeof LENGTHS / sizeof LENGTHS[0]; i++) {
        put("length ");
        put_hex((DWORD)(LENGTHS[i] >> 32));
        put_hex((DWORD)LENGTHS[i]);
        put("\r\n");
        prepare("long", 0, LENGTHS[i], 0, NULL);
    }
    for (i = 0; i < sizeof PERIODS / sizeof PERIODS[0]; i++) {
        put("period ");
        put_hex((DWORD)(PERIODS[i] >> 32));
        put_hex((DWORD)PERIODS[i]);
        put("\r\n");
        prepare("period", 0, 400000, PERIODS[i], NULL);
    }
    CoTaskMemFree(mix);
    CoUninitialize();
    put("wasapipairs: end\r\n");
    ExitProcess(42);
}
