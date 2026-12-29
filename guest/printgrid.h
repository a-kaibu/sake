/*
 * 書式の読み取りのゲストの型紙。UNIT と関数の名前を決めた crtprintgrid.c・wcsprintgrid.c が取り込む。
 *
 * `%` の後に ALPHABET の字を 0 から 3 個並べた全ての書式を、`_snprintf` の仲間 (緩い) と `sprintf_s` の仲間 (書式を確かめる) で書く。
 * 引数は 7・3・65・66。行 (書式の `*` は `x` と書く) は `書式=緩い答え印:文|確かめる答え印:文` (印は safecall.h)。
 */
#include "row.h"
#include "crt.h"
#include "crtcase.h"
#define ROOM 40
#include "safecall.h"
int _fltused = 0;

IMPORT int SNPRINT(UNIT *text, size_t count, const UNIT *format, ...);
IMPORT int SPRINT_S(UNIT *text, size_t size, const UNIT *format, ...);

static const char ALPHABET[13] = {'%', '-', '0', ' ', '5', '.', '*', 'l', 'h', 'I', 'w', 'd', 'q'};

static void add_result(int answer) {
    DWORD at;
    add_number((DWORD)answer);
    add_marks();
    add(':');
    for (at = 0; at < ROOM && buffer[at] != 0; at++) {
        add((char)buffer[at]);
    }
}

static void fresh(void) {
    DWORD at;
    for (at = 0; at < ROOM; at++) {
        buffer[at] = 0;
    }
    begin();
}

void entry(void) {
    DWORD length, code, end, at;
    UNIT format[6];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put(NAME ": start\r\n");
    AddVectoredExceptionHandler(1, noticed);
    for (length = 0, end = 1; length < 4; length++, end *= 13) {
        for (code = 0; code < end; code++) {
            DWORD rest = code;
            int answer;
            format[0] = '%';
            add('%');
            for (at = 0; at < length; at++) {
                format[at + 1] = (UNIT)ALPHABET[rest % 13];
                add(ALPHABET[rest % 13] == '*' ? 'x' : ALPHABET[rest % 13]);
                rest /= 13;
            }
            format[length + 1] = 0;
            add('=');
            fresh();
            answer = SNPRINT(buffer, ROOM - 1, format, 7, 3, 65, 66);
            add_result(answer);
            add('|');
            fresh();
            answer = SPRINT_S(buffer, ROOM - 1, format, 7, 3, 65, 66);
            add_result(answer);
            finish();
        }
    }
    put(NAME ": end\r\n");
    ExitProcess(42);
}
