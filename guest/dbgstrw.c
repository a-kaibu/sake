/*
 * OutputDebugStringW (kernel32) の縦断シナリオ。デバッガの付いていないプロセスで、普通の文字列、空の文字列、NULL、
 * デバッガへ渡す区画 (4 KiB) より長い文字列を渡し、最後のエラー (前に 1234 にする) と、FS:[0] の連なりのハンドラが
 * 見た例外の数を書く。最後に、終わりがページの終わりに掛かって読めない文字列を渡す。
 */
#include "sehseen.h"

#ifndef PRINT
#define PRINT OutputDebugStringW
#define NAME "dbgstrw"
#define TEXT(text) L##text
typedef unsigned short UNIT;
#define JAPANESE L"\x3055\x3051\n"
#endif
typedef const UNIT *Given;
IMPORT void WINAPI PRINT(Given text);

#define MARK 1234u
#ifndef UNITS
#define UNITS 0x1800u
#endif

/* 渡す文字列と、呼んだ後の最後のエラー。 */
static Given given;
static DWORD left;

/* ハンドラが見た例外の数と、最後の記録。 */
static DWORD caught;
static DWORD seen_code;
static DWORD seen_params;
static DWORD seen_info0;
static DWORD seen_info1;

static int __cdecl on_fault(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)ctx;
    (void)dispatcher;
    caught++;
    seen_code = record->code;
    seen_params = record->params;
    seen_info0 = record->params > 0 ? record->info[0] : 0xFFFFFFFFu;
    seen_info1 = record->params > 1 ? record->info[1] - (DWORD)given : 0xFFFFFFFFu;
    unwind_to(frame, record, 0);
    resume_at(frame);
}

static void write_out(void) {
    SetLastError(MARK);
    PRINT(given);
    left = GetLastError();
}

static void debug(const char *name, Given text) {
    Registration frame;
    DWORD escaped;
    given = text;
    left = 0;
    caught = 0;
    escaped = attempt(&frame, on_fault, write_out);
    put(name);
    put(":\r\n");
    line("  escaped", escaped);
    line("  caught", caught);
    line("  error", left);
}

void entry(void) {
    UNIT *text;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put(NAME ": start\r\n");
    debug("first", TEXT("sake\n"));
    debug("again", TEXT("sake\n"));
    debug("japanese", JAPANESE);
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
    line("  code", seen_code);
    line("  params", seen_params);
    line("  info0", seen_info0);
    line("  info1", seen_info1);
    put(NAME ": end\r\n");
    ExitProcess(42);
}
