/*
 * 書式の字のゲストの型紙。UNIT と関数の名前を決めた crtprintletter.c・wcsprintletter.c が取り込む。
 *
 * `%` の後に、大きさの字を 0 から 2 個と全ての英字を並べた書式を、`_snprintf` の仲間と `sprintf_s` の仲間で書く。初めの引数は、決まった番地
 * 0x20018104 の計数つきの文字列 (長さ 4、最大 8、番地 0x20018204、中身は `A` 0 `B` 0)、次は 3。
 * 行は `書式=緩い答え印:文|確かめる答え印` (印は safecall.h。文の印字できない字は `{値}`)。
 */
#include "row.h"
#include "crt.h"
#include "crtcase.h"
#define ROOM 60
#include "safecall.h"
int _fltused = 0;

IMPORT void *WINAPI VirtualAlloc(void *address, size_t size, DWORD type, DWORD protect);
IMPORT int SNPRINT(UNIT *text, size_t count, const UNIT *format, ...);
IMPORT int SPRINT_S(UNIT *text, size_t size, const UNIT *format, ...);

#define PAGES 0x20010000u
#define COUNTED 0x20018104u
#define TEXT 0x20018204u

/* 大きさの字。 */
static const char SIZES[8] = {'h', 'l', 'w', 'I', 'z', 'j', 't', 'q'};

static void fresh(void) {
    DWORD at;
    for (at = 0; at < ROOM; at++) {
        buffer[at] = 0;
    }
    begin();
}

static void run_format(const UNIT *format) {
    DWORD at;
    int answer;
    for (at = 0; format[at] != 0; at++) {
        add((char)format[at]);
    }
    add('=');
    fresh();
    answer = SNPRINT(buffer, ROOM - 1, format, COUNTED, 3, 65, 66);
    add_number((DWORD)answer);
    add_marks();
    add(':');
    for (at = 0; at < ROOM && buffer[at] != 0; at++) {
        if (buffer[at] >= ' ' && buffer[at] < 0x7F) {
            add((char)buffer[at]);
        } else {
            add('{');
            add_number((DWORD)buffer[at] & 0xFFFFu);
            add('}');
        }
    }
    add('|');
    fresh();
    answer = SPRINT_S(buffer, ROOM - 1, format, COUNTED, 3, 65, 66);
    add_number((DWORD)answer);
    add_marks();
    finish();
}

static void run_letters(UNIT *format, DWORD length, const char *letters) {
    for (; *letters != 0; letters++) {
        format[length] = (UNIT)*letters;
        format[length + 1] = 0;
        run_format(format);
    }
}

void entry(void) {
    static const char LETTERS[] = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";
    static const char CONVERSIONS[] = "duscCSZpf";
    unsigned short *counted = (unsigned short *)COUNTED;
    DWORD first, second;
    UNIT format[6];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put(NAME ": start\r\n");
    AddVectoredExceptionHandler(1, noticed);
    VirtualAlloc((void *)PAGES, 0x10000, 0x3000, 4);
    counted[0] = 4;
    counted[1] = 8;
    *(DWORD *)&counted[2] = TEXT;
    ((char *)TEXT)[0] = 'A';
    ((char *)TEXT)[2] = 'B';
    format[0] = '%';
    run_letters(format, 1, LETTERS);
    for (first = 0; first < 8; first++) {
        format[1] = (UNIT)SIZES[first];
        run_letters(format, 2, CONVERSIONS);
        for (second = 0; second < 8; second++) {
            format[2] = (UNIT)SIZES[second];
            run_letters(format, 3, "dsZ");
        }
    }
    put(NAME ": end\r\n");
    ExitProcess(42);
}
