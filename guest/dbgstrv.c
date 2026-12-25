/*
 * ベクタ化された例外のハンドラが見る OutputDebugStringW (kernel32) の縦断シナリオ。デバッガの付いていないプロセスで、
 * ハンドラが見た例外 (番号、旗、引数の数、長さ、文字列、最後のエラー) を起きた順に書く:
 *
 * - 探し続けるハンドラ一つと二つ、FS:[0] の連なりのハンドラが呼ばれるか。
 * - 一つ目か二つ目か両方に続けると答えたとき、次の例外が起きるか、続ける時のハンドラが呼ばれるか、呼び出しが戻るか。
 * - 空の文字列、NULL、4 KiB より長い文字列、終わりまで読めない文字列。
 *
 * 番地そのものは書かず、渡した文字列と同じか、二つの例外の ANSI の番地が同じかだけを書く。
 */
#include "sehseen.h"

#ifndef PRINT
#define PRINT OutputDebugStringW
#define NAME "dbgstrv"
#define TEXT(text) L##text
typedef unsigned short UNIT;
#endif
typedef const UNIT *Given;
typedef long(WINAPI *Vectored)(Pointers *pointers);

IMPORT void WINAPI PRINT(Given text);
IMPORT void *WINAPI AddVectoredExceptionHandler(DWORD first, Vectored handler);
IMPORT DWORD WINAPI RemoveVectoredExceptionHandler(void *handle);
IMPORT void *WINAPI AddVectoredContinueHandler(DWORD first, Vectored handler);
IMPORT DWORD WINAPI RemoveVectoredContinueHandler(void *handle);

#define MARK 1234u
#define WIDE_CODE 0x4001000Au
#define ANSI_CODE 0x40010006u
#ifndef UNITS
#define UNITS 0x1800u
#endif
#define MOST 8u

/* 渡す文字列と、呼んだ後の最後のエラー。 */
static Given given;
static DWORD left;
static DWORD returned;

/* ハンドラが見た例外。 */
typedef struct {
    char name;
    DWORD code, flags, params, error, units, same_text, bytes;
    char text[9];
} Event;

static Event events[MOST];
static DWORD count;
static DWORD ansi_address[2];

/* 続けると答える例外の番号。 */
static DWORD resume_first;
static DWORD resume_second;

static void copy(char *to, const char *from, DWORD bytes) {
    DWORD i;
    for (i = 0; i < 8 && i < bytes && from[i] != 0; i++) {
        to[i] = from[i] == '\n' ? '/' : from[i];
    }
    to[i] = 0;
}

static void see(char name, ExceptionRecord *record) {
    Event *event;
    DWORD error = GetLastError();
    if (count >= MOST) {
        return;
    }
    event = &events[count];
    count++;
    event->name = name;
    event->code = record->code;
    event->flags = record->flags;
    event->params = record->params;
    event->error = error;
    event->units = 0;
    event->same_text = 0;
    event->bytes = 0;
    event->text[0] = 0;
    if (record->code == WIDE_CODE && record->params == 4) {
        event->units = record->info[0];
        event->same_text = record->info[1] == (DWORD)given ? 1u : 0u;
        event->bytes = record->info[2];
        ansi_address[0] = record->info[3];
        copy(event->text, (const char *)record->info[3], record->info[2]);
    }
    if (record->code == ANSI_CODE && record->params == 2) {
        event->bytes = record->info[0];
        event->same_text = record->info[1] == (DWORD)given ? 1u : 0u;
        ansi_address[1] = record->info[1];
        copy(event->text, (const char *)record->info[1], record->info[0]);
    }
}

static long WINAPI watch_a(Pointers *pointers) {
    DWORD code = pointers->record->code;
    see('a', pointers->record);
    return code == resume_first || code == resume_second ? EXCEPTION_CONTINUE_EXECUTION : 0;
}

static long WINAPI watch_b(Pointers *pointers) {
    see('b', pointers->record);
    return 0;
}

static long WINAPI after_x(Pointers *pointers) {
    see('x', pointers->record);
    return 0;
}

static int __cdecl on_fault(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)ctx;
    (void)dispatcher;
    see('S', record);
    unwind_to(frame, record, 0);
    resume_at(frame);
}

static void write_out(void) {
    SetLastError(MARK);
    PRINT(given);
    left = GetLastError();
    returned = 1;
}

static void debug(const char *name, Given text) {
    Registration frame;
    DWORD i;
    given = text;
    left = 0;
    returned = 0;
    count = 0;
    ansi_address[0] = 0;
    ansi_address[1] = 1;
    attempt(&frame, on_fault, write_out);
    put(name);
    put(":\r\n");
    for (i = 0; i < count; i++) {
        char who[2];
        who[0] = events[i].name;
        who[1] = 0;
        put(" by=");
        put(who);
        put("\r\n");
        line("  code", events[i].code);
        line("  flags", events[i].flags);
        line("  params", events[i].params);
        line("  error", events[i].error);
        line("  units", events[i].units);
        line("  same_text", events[i].same_text);
        line("  bytes", events[i].bytes);
        put("  text=");
        put(events[i].text);
        put("\r\n");
    }
    line(" same_ansi", ansi_address[0] == ansi_address[1] ? 1u : 0u);
    line(" returned", returned);
    line(" error", left);
}

void entry(void) {
    UNIT *text;
    void *a;
    void *b;
    void *x;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put(NAME ": start\r\n");
    a = AddVectoredExceptionHandler(0, watch_a);
    x = AddVectoredContinueHandler(0, after_x);
    debug("one", TEXT("sake\n"));
    b = AddVectoredExceptionHandler(0, watch_b);
    debug("two", TEXT("sake\n"));
    debug("empty", TEXT(""));
    debug("null", NULL);
    text = (UNIT *)VirtualAlloc(NULL, 0x4000, 0x2000, PAGE_READWRITE);
    VirtualAlloc(text, UNITS * sizeof(UNIT), 0x1000, PAGE_READWRITE);
    for (i = 0; i < UNITS; i++) {
        text[i] = 'a';
    }
    text[UNITS - 1] = 0;
    debug("long", text);
    text[UNITS - 1] = 'a';
    debug("unterminated", text + UNITS - 4);
    resume_first = WIDE_CODE;
    debug("resume_wide", TEXT("sake\n"));
    resume_first = ANSI_CODE;
    debug("resume_ansi", TEXT("sake\n"));
    resume_second = WIDE_CODE;
    debug("resume_both", TEXT("sake\n"));
    resume_first = 0;
    resume_second = 0;
    RemoveVectoredExceptionHandler(a);
    RemoveVectoredExceptionHandler(b);
    RemoveVectoredContinueHandler(x);
    debug("removed", TEXT("sake\n"));
    put(NAME ": end\r\n");
    ExitProcess(42);
}
