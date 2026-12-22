/*
 * FormatMessageW の、渡した文 (FORMAT_MESSAGE_FROM_STRING) への差し込みを問うゲスト。Unity が Windows の版の文を作るのに使う。
 *
 * - 番号だけ・!s!・!u!・!d!・!x!・!#x! の差し込み、同じ番号の二度目、番号の飛び、二桁の番号。
 * - %% と %0 と %n と差し込みの無い文、空の文、制御文字のある文。
 * - va_list と ARGUMENT_ARRAY の引数、呼んだ後の va_list。
 * - ALLOCATE_BUFFER と、足りない入れ物。
 *
 * 各行の前に最後のエラーを 1234 にし、入れ物は 'Z' で埋めておく。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT DWORD WINAPI FormatMessageW(DWORD flags, const void *source, DWORD id, DWORD language, WCHAR *buffer, DWORD size, void *arguments);
IMPORT HANDLE WINAPI LocalFree(HANDLE memory);

#define STRING 0x0400u
#define ARRAY 0x2000u
#define ALLOCATE 0x0100u
#define ROOM 200u

static WCHAR units[ROOM], source[ROOM], windows[16], bits[16], pack[4];

static WCHAR *widen(WCHAR *to, const char *text) {
    DWORD i = 0;
    do {
        to[i] = (unsigned char)text[i];
    } while (text[i++] != 0);
    return to;
}

/* 印字できる字はそのまま、他は <0x..> で、`many` 個まで。 */
static void show(const WCHAR *text, DWORD many) {
    char one[2] = {0, 0};
    DWORD i;
    put(" [");
    for (i = 0; i < many; i++) {
        if (text[i] >= 0x20 && text[i] < 0x7F) {
            one[0] = (char)text[i];
            put(one);
        } else {
            put("<");
            put_hex(text[i]);
            put(">");
        }
    }
    put("]");
}

static void ask(const char *name, DWORD flags, const char *text, DWORD size, const DWORD *words) {
    const DWORD *list = words;
    DWORD i, many, error;
    for (i = 0; i < ROOM; i++) {
        units[i] = 'Z';
    }
    SetLastError(1234u);
    many = FormatMessageW(flags, widen(source, text), 0, 0, units, size, flags & ARRAY ? (void *)words : (void *)&list);
    error = GetLastError();
    put(name);
    put(" n=");
    put_hex(many);
    put(" error=");
    put_hex(error);
    put(" moved=");
    put_hex((DWORD)(list - words));
    show(units, many != 0 ? many + 2 : size < 3 ? 3 : size > 8 ? 8 : size);
    put("\r\n");
}

static void both(const char *name, const char *text, const DWORD *words) {
    ask(name, STRING, text, ROOM, words);
    ask("  array", STRING | ARRAY, text, ROOM, words);
}

void entry(void) {
    DWORD version[6], numbers[12], failed[2], i, many;
    const DWORD *list = version;
    WCHAR *made = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    version[0] = (DWORD)widen(windows, "Windows 10");
    version[1] = (DWORD)widen(pack, "");
    version[2] = 10;
    version[3] = 0;
    version[4] = 19045;
    version[5] = (DWORD)widen(bits, " 64bit");
    for (i = 0; i < 12; i++) {
        numbers[i] = 0xFFFFFFF0u + i * 3;
    }
    put("fmtinsert: start\r\n");
    both("version", "%1!s! %2!s! (%3!u!.%4!u!.%5!u!)%6!s!", version);
    both("bare", "<%1> <%2>", version);
    both("twice", "%1!s!%1!s!%3!u!%3!u!", version);
    both("skip", "%6!s!%3!u!", version);
    both("signed", "%1!d! %2!d! %3!d! %6!d! %7!d!", numbers);
    both("unsigned", "%1!u! %6!u! %12!u!", numbers);
    both("hex", "%1!x! %6!x! %1!#x! %6!#x!", numbers);
    failed[0] = 0x80070005u;
    failed[1] = version[0];
    both("error", "failed with error %1!#x!: %2!s!", failed);
    both("percent", "100%% %1!u!", version + 2);
    both("end", "a%0b", version);
    both("plain", "plain text", version);
    both("empty", "", version);
    both("ended", "%0", version);
    both("tab", "a\tb", version);
    ask("exact", STRING, "%1!s!", 10, version);
    ask("room", STRING, "%1!s!", 11, version);
    ask("short", STRING, "%1!s!", 4, version);
    ask("none", STRING, "%1!s!", 0, version);
    ask("ignored", STRING | 0x200u, "%1!s! %%", ROOM, version);
    SetLastError(1234u);
    many = FormatMessageW(STRING | ALLOCATE, widen(source, "%1!s! %2!s! (%3!u!.%4!u!.%5!u!)%6!s!"), 0, 0, (WCHAR *)&made, 0, &list);
    line("allocated.error", GetLastError());
    line("allocated.n", many);
    line("allocated.moved", (DWORD)(list - version));
    put("allocated");
    show(made, many + 1);
    put("\r\n");
    line("allocated.free", (DWORD)LocalFree(made));
    made = (WCHAR *)0x11;
    SetLastError(1234u);
    many = FormatMessageW(STRING | ALLOCATE, widen(source, ""), 0, 0, (WCHAR *)&made, 0, &list);
    line("hollow.error", GetLastError());
    line("hollow.n", many);
    line("hollow.made", made == (WCHAR *)0x11 ? 0x11 : made != NULL);
    put("fmtinsert: end\r\n");
    ExitProcess(42);
}
