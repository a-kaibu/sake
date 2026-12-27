/*
 * イベントの追跡 (ETW の古い形) の提供者の関数 (advapi32 の RegisterTraceGuidsW・UnregisterTraceGuids・TraceEvent・
 * GetTraceLoggerHandle・GetTraceEnableLevel・GetTraceEnableFlags)。追跡のセッションが無いときの答えを見る。
 */
#include "out.h"

typedef unsigned long long TRACEHANDLE;

typedef struct {
    const void *guid;
    HANDLE registration;
} TRACE_GUID_REGISTRATION;

IMPORT DWORD WINAPI RegisterTraceGuidsW(void *request, void *context, const void *control, DWORD count, TRACE_GUID_REGISTRATION *guids,
                                        const void *image, const void *resource, TRACEHANDLE *handle);
IMPORT DWORD WINAPI UnregisterTraceGuids(TRACEHANDLE handle);
IMPORT DWORD WINAPI TraceEvent(TRACEHANDLE handle, void *event);
IMPORT TRACEHANDLE WINAPI GetTraceLoggerHandle(void *buffer);
IMPORT unsigned char WINAPI GetTraceEnableLevel(TRACEHANDLE handle);
IMPORT DWORD WINAPI GetTraceEnableFlags(TRACEHANDLE handle);

static const unsigned char CONTROL[16] = {0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 1, 2, 3, 4, 5, 6, 7, 8};
static const unsigned char EVENT_GUID[16] = {0x99, 0x88, 0x77, 0x66, 0x55, 0x44, 0x33, 0x22, 8, 7, 6, 5, 4, 3, 2, 1};

static DWORD WINAPI control_callback(DWORD code, void *context, DWORD *size, void *buffer) {
    (void)context;
    (void)size;
    (void)buffer;
    line("callback", code);
    return 0;
}

/* 呼ぶ前に最後のエラーを印にし、戻り値と最後のエラーを書く。 */
static void answer(const char *name, DWORD value) {
    DWORD error = GetLastError();
    line(name, value);
    line(" error", error);
    SetLastError(0x1234);
}

static DWORD event[16];

static void header(DWORD size) {
    DWORD i;
    for (i = 0; i < 16; i++) {
        event[i] = 0;
    }
    event[0] = size;
    for (i = 0; i < 16; i++) {
        ((unsigned char *)event)[24 + i] = EVENT_GUID[i];
    }
}

static void provider(const char *name, TRACEHANDLE handle) {
    TRACEHANDLE logger;
    put(name);
    put(":\r\n");
    SetLastError(0x1234);
    answer("level", GetTraceEnableLevel(handle));
    answer("flags", GetTraceEnableFlags(handle));
    header(48);
    answer("event", TraceEvent(handle, event));
    header(0);
    answer("event-empty", TraceEvent(handle, event));
    logger = GetTraceLoggerHandle(NULL);
    answer("logger-low", (DWORD)logger);
    line(" high", (DWORD)(logger >> 32));
}

void entry(void) {
    TRACE_GUID_REGISTRATION guids[2] = {{EVENT_GUID, NULL}, {CONTROL, NULL}};
    TRACEHANDLE handle = 0x1111111122222222ull, second = 0, logger;
    static unsigned char wnode[64];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    SetLastError(0x1234);
    answer("register", RegisterTraceGuidsW((void *)control_callback, NULL, CONTROL, 2, guids, NULL, NULL, &handle));
    line(" handle-set", handle != 0x1111111122222222ull && handle != 0);
    line(" guid0", guids[0].registration != NULL);
    line(" guid1", guids[1].registration != NULL);
    answer("register-again", RegisterTraceGuidsW((void *)control_callback, NULL, CONTROL, 0, NULL, NULL, NULL, &second));
    line(" same", second == handle);
    provider("zero", 0);
    provider("invalid", ~0ull);
    provider("registration", handle);
    logger = GetTraceLoggerHandle(wnode);
    answer("logger-wnode-low", (DWORD)logger);
    line(" high", (DWORD)(logger >> 32));
    answer("unregister", UnregisterTraceGuids(handle));
    answer("unregister-twice", UnregisterTraceGuids(handle));
    answer("unregister-second", UnregisterTraceGuids(second));
    answer("unregister-zero", UnregisterTraceGuids(0));
    answer("unregister-invalid", UnregisterTraceGuids(~0ull));
    second = 0x1111111122222222ull;
    answer("register-no-request", RegisterTraceGuidsW(NULL, NULL, CONTROL, 0, NULL, NULL, NULL, &second));
    line(" kept", second == 0x1111111122222222ull);
    line(" zeroed", second == 0);
    second = 0x1111111122222222ull;
    answer("register-no-control", RegisterTraceGuidsW((void *)control_callback, NULL, NULL, 0, NULL, NULL, NULL, &second));
    line(" kept", second == 0x1111111122222222ull);
    line(" zeroed", second == 0);
    answer("register-no-handle", RegisterTraceGuidsW((void *)control_callback, NULL, CONTROL, 0, NULL, NULL, NULL, NULL));
    second = 0x1111111122222222ull;
    answer("register-null-guids", RegisterTraceGuidsW((void *)control_callback, NULL, CONTROL, 1, NULL, NULL, NULL, &second));
    line(" kept", second == 0x1111111122222222ull);
    put("finished\r\n");
    ExitProcess(42);
}
