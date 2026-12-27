/*
 * イベントの追跡 (ETW の古い形) の提供者の関数 (advapi32 の RegisterTraceGuidsW・UnregisterTraceGuids・TraceEvent・
 * GetTraceLoggerHandle・GetTraceEnableLevel・GetTraceEnableFlags)。追跡のセッションが無いときの答えを見る。
 */
#ifdef _WIN64
#include "out.h"
#else
#include "sehseen.h"
#endif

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
static void report(const char *name, DWORD value) {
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
    report("level", GetTraceEnableLevel(handle));
    report("flags", GetTraceEnableFlags(handle));
    header(48);
    report("event", TraceEvent(handle, event));
    header(0);
    report("event-empty", TraceEvent(handle, event));
    logger = GetTraceLoggerHandle(NULL);
    report("logger-low", (DWORD)logger);
    line(" high", (DWORD)(logger >> 32));
}

/* 一度も登録していない値の番号と、WNODE_HEADER (BufferSize・HistoricalContext) の形。 */
static void others(TRACEHANDLE live) {
    static const TRACEHANDLE VALUES[] = {1,      0x1234, 0x100000000ull, 0xFFFFFFFFull, 0xFFFFFFFF00000000ull,
                                         63,     64,     65,             0x7F,          0x80,
                                         0xFF,   0x100,  0xFFFE,         0x10000,       0x120000 + 64,
                                         0xFFFF};
    static const DWORD SIZES[] = {0, 47, 48, 64};
    static const TRACEHANDLE CONTEXTS[] = {0, 1, ~0ull};
    static DWORD wnode[16];
    DWORD i, j;
    for (i = 0; i < 16; i++) {
        line("value", (DWORD)VALUES[i]);
        line(" high", (DWORD)(VALUES[i] >> 32));
        report("level", GetTraceEnableLevel(VALUES[i]));
        report("flags", GetTraceEnableFlags(VALUES[i]));
        header(48);
        report("event", TraceEvent(VALUES[i], event));
        report("unregister", UnregisterTraceGuids(VALUES[i]));
    }
    /* 番号の下の 16 ビット (ロガーの番号) の受け付けられる境と、TraceEvent の特別な番号を探す。 */
    for (i = 0x42; i < 0x7F; i++) {
        SetLastError(0x1234);
        GetTraceEnableLevel(i);
        line("id", i);
        line(" error", GetLastError());
    }
    SetLastError(0x1234);
    report("event-1ffff", TraceEvent(0x1FFFF, event));
    report("event-fffffffe", TraceEvent(0xFFFFFFFEull, event));
    report("event-1ffffffff", TraceEvent(0x1FFFFFFFFull, event));
    /* TraceEvent の特別な番号の範囲 (下の 32 ビット) を探す。 */
    {
        static const DWORD LOW[] = {0x7FFFFFFF, 0x80000000, 0x80000001, 0xFFFF0000, 0xFFFF0001, 0xFFFFFF00, 0xFFFFFFF0,
                                    0xFFFFFFF8, 0xFFFFFFF9, 0xFFFFFFFA, 0xFFFFFFFB, 0xFFFFFFFC, 0xFFFFFFFD};
        for (i = 0; i < sizeof(LOW) / sizeof(LOW[0]); i++) {
            line("low", LOW[i]);
            report("event", TraceEvent(LOW[i], event));
        }
    }
    /* 下の 32 ビットのどのバイトで答えが変わるかを探す。6 でない答えだけを書く。 */
    {
        static const DWORD BASES[] = {0, 0x00000001, 0x0000FFFF, 0x80000000, 0x80000001};
        DWORD shift, base, code;
        for (base = 0; base < sizeof(BASES) / sizeof(BASES[0]); base++) {
            for (shift = 16; shift < 32; shift += 8) {
                line("base", BASES[base]);
                line(" shift", shift);
                for (i = 0; i < 0x100; i++) {
                    code = TraceEvent(BASES[base] | (i << shift), event);
                    if (code != 6) {
                        line(" byte", i);
                        line("  event", code);
                    }
                }
            }
        }
        SetLastError(0x1234);
    }
    header(47);
    report("event-short", TraceEvent(~0ull, event));
    header(48);
    report("event-live", TraceEvent(live, event));
    for (i = 0; i < 4; i++) {
        for (j = 0; j < 3; j++) {
            TRACEHANDLE logger;
            wnode[0] = SIZES[i];
            wnode[2] = (DWORD)CONTEXTS[j];
            wnode[3] = (DWORD)(CONTEXTS[j] >> 32);
            line("wnode-size", SIZES[i]);
            line(" context", (DWORD)CONTEXTS[j]);
            logger = GetTraceLoggerHandle(wnode);
            report("logger", (DWORD)logger);
            line(" high", (DWORD)(logger >> 32));
        }
    }
}

#ifndef _WIN64
/* 触れない番地や NULL の引数。例外の番号・読みか書きか・番地を書く。 */
static int __cdecl on_fault(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)ctx;
    (void)dispatcher;
    seen = *record;
    unwind_to(frame, record, 0);
    resume_at(frame);
}

#define BAD ((void *)0x1000)

static DWORD which;
static DWORD got;
static TRACEHANDLE current;

static void call(void) {
    static TRACE_GUID_REGISTRATION one[1] = {{EVENT_GUID, NULL}};
    TRACEHANDLE handle = 0;
    SetLastError(0x1234);
    switch (which) {
    case 0: got = RegisterTraceGuidsW((void *)control_callback, NULL, CONTROL, 1, NULL, NULL, NULL, &handle); break;
    case 1: got = RegisterTraceGuidsW((void *)control_callback, NULL, BAD, 0, NULL, NULL, NULL, &handle); break;
    case 2: got = RegisterTraceGuidsW((void *)control_callback, NULL, CONTROL, 0, NULL, NULL, NULL, BAD); break;
    case 3: got = RegisterTraceGuidsW((void *)control_callback, NULL, CONTROL, 1, BAD, NULL, NULL, &handle); break;
    case 4: got = RegisterTraceGuidsW((void *)control_callback, NULL, CONTROL, 0, NULL, BAD, BAD, &handle); break;
    case 5: got = RegisterTraceGuidsW(BAD, NULL, CONTROL, 1, one, NULL, NULL, &handle); break;
    case 6: got = TraceEvent(0, NULL); break;
    case 7: got = TraceEvent(~0ull, NULL); break;
    case 8: got = TraceEvent(current, NULL); break;
    case 9: got = TraceEvent(0, BAD); break;
    case 10: got = TraceEvent(~0ull, BAD); break;
    case 11: got = (DWORD)GetTraceLoggerHandle(BAD); break;
    default: got = 0; break;
    }
}

static void faults(TRACEHANDLE live) {
    current = live;
    for (which = 0; which < 12; which++) {
        Registration frame;
        line("fault-case", which);
        if (attempt(&frame, on_fault, call) == 0) {
            line(" result", got);
            line(" error", GetLastError());
        } else {
            line(" raised", seen.code);
            line(" write", seen.info[0]);
            line(" at", seen.info[1]);
        }
    }
}
#endif

void entry(void) {
    TRACE_GUID_REGISTRATION guids[2] = {{EVENT_GUID, NULL}, {CONTROL, NULL}};
    TRACEHANDLE handle = 0x1111111122222222ull, second = 0, logger;
    static unsigned char wnode[64];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    SetLastError(0x1234);
    report("register", RegisterTraceGuidsW((void *)control_callback, NULL, CONTROL, 2, guids, NULL, NULL, &handle));
    line(" handle-set", handle != 0x1111111122222222ull && handle != 0);
    line(" guid0", guids[0].registration != NULL);
    line(" guid1", guids[1].registration != NULL);
    report("register-again", RegisterTraceGuidsW((void *)control_callback, NULL, CONTROL, 0, NULL, NULL, NULL, &second));
    line(" same", second == handle);
    provider("zero", 0);
    provider("invalid", ~0ull);
    provider("registration", handle);
    logger = GetTraceLoggerHandle(wnode);
    report("logger-wnode-low", (DWORD)logger);
    line(" high", (DWORD)(logger >> 32));
    report("unregister", UnregisterTraceGuids(handle));
    report("unregister-twice", UnregisterTraceGuids(handle));
    report("unregister-second", UnregisterTraceGuids(second));
    report("unregister-zero", UnregisterTraceGuids(0));
    report("unregister-invalid", UnregisterTraceGuids(~0ull));
    second = 0x1111111122222222ull;
    report("register-no-request", RegisterTraceGuidsW(NULL, NULL, CONTROL, 0, NULL, NULL, NULL, &second));
    line(" kept", second == 0x1111111122222222ull);
    line(" zeroed", second == 0);
    second = 0x1111111122222222ull;
    report("register-no-control", RegisterTraceGuidsW((void *)control_callback, NULL, NULL, 0, NULL, NULL, NULL, &second));
    line(" kept", second == 0x1111111122222222ull);
    line(" zeroed", second == 0);
    report("register-no-handle", RegisterTraceGuidsW((void *)control_callback, NULL, CONTROL, 0, NULL, NULL, NULL, NULL));
    guids[0].registration = NULL;
    report("register-count-zero", RegisterTraceGuidsW((void *)control_callback, NULL, CONTROL, 0, guids, NULL, NULL, &second));
    line(" guid0", guids[0].registration != NULL);
    report("register-two", RegisterTraceGuidsW((void *)control_callback, NULL, CONTROL, 2, guids, NULL, NULL, &second));
    line(" guids-same", guids[0].registration == guids[1].registration);
    others(second);
#ifndef _WIN64
    faults(second);
#endif
    put("finished\r\n");
    ExitProcess(42);
}
