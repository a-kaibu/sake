/*
 * UTF-16 の全ての単位の、ANSI コードページのバイトの測定 (user32 の CreateAcceleratorTableW・CopyAcceleratorTableA)。
 *
 * W で作った表の文字の行を A で写すと、キーの下位のバイトだけが ANSI のバイトに替わる (guest/accelmake.c)。その規則で、最も近い
 * 文字への置き換えも含む 1252 の表を測る。`?` (0x3F) になる単位と、ASCII は書かない。一行は上位のバイトが同じ単位で、
 * `単位の下位のバイト:ANSI のバイト` を並べる。build.rs がこの出力から表を作る。
 */
#include "out.h"
#include "user.h"

#define ROWS 0x4000

typedef struct {
    unsigned char flags;
    unsigned short key;
    unsigned short command;
} ACCEL;

IMPORT HANDLE WINAPI CreateAcceleratorTableW(const ACCEL *rows, int count);
IMPORT int WINAPI CopyAcceleratorTableA(HANDLE table, ACCEL *rows, int count);
IMPORT BOOL WINAPI DestroyAcceleratorTable(HANDLE table);

static ACCEL rows[ROWS];
static ACCEL copied[ROWS];
static char text[16 * 0x100];

static DWORD hex(DWORD at, DWORD value, int digits) {
    int i;
    for (i = digits - 1; i >= 0; i--) {
        text[at++] = "0123456789abcdef"[value >> (4 * i) & 15];
    }
    return at;
}

static void page(DWORD first) {
    DWORD at = 0;
    DWORD start;
    DWORD i;
    for (i = 0; i < 4; i++) {
        text[at++] = "fit."[i];
    }
    at = hex(at, first >> 8, 2);
    text[at++] = '=';
    start = at;
    for (i = 0; i < 0x100; i++) {
        DWORD byte = copied[(first + i) % ROWS].key & 0xFF;
        if (byte != '?' && first + i >= 0x80) {
            at = hex(at, i, 2);
            text[at++] = ':';
            at = hex(at, byte, 2);
            text[at++] = ' ';
        }
    }
    if (at != start) {
        text[at] = 0;
        put(text);
        put("\r\n");
    }
}

void entry(void) {
    DWORD base;
    DWORD i;
    HANDLE table;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (base = 0; base < 0x10000; base += ROWS) {
        for (i = 0; i < ROWS; i++) {
            rows[i].key = (unsigned short)(base + i);
        }
        table = CreateAcceleratorTableW(rows, ROWS);
        if (CopyAcceleratorTableA(table, copied, ROWS) != ROWS) {
            ExitProcess(1);
        }
        DestroyAcceleratorTable(table);
        for (i = 0; i < ROWS; i += 0x100) {
            page(base + i);
        }
    }
    put("bestfit: exit\r\n");
    ExitProcess(42);
}
