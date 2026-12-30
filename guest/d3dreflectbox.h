/*
 * D3DReflect に渡す入れ物を、区画を足して組み立てる道具。d3dreflectedge.c と d3dreflectsign.c が使う。
 */
#ifndef D3DREFLECTBOX_H
#define D3DREFLECTBOX_H

#include "d3dreflect.h"
#include "dxbc.h"

#define SOME(list) (sizeof list / sizeof list[0])

static DWORD box[1024];
static DWORD bodies[1024];
static DWORD filled;
static DWORD places[8];
static DWORD chunks;
static DWORD words[256];

static void begin(void) {
    chunks = 0;
    filled = 0;
}

/* 印 `tag` の区画を足す。 */
static void add(const char *tag, const void *data, DWORD size) {
    unsigned char *to = (unsigned char *)bodies;
    DWORD i;
    places[chunks++] = filled;
    for (i = 0; i < 4; i++) {
        to[filled + i] = (unsigned char)tag[i];
        to[filled + 4 + i] = (unsigned char)(size >> (8 * i));
    }
    for (i = 0; i < size; i++) {
        to[filled + 8 + i] = ((const unsigned char *)data)[i];
    }
    filled += 8 + size;
}

/* 印の先頭の 3 文字が `tag` と同じ区画があるか。 */
static int have(const char *tag) {
    DWORD i;
    for (i = 0; i < chunks; i++) {
        const char *at = (const char *)bodies + places[i];
        if (at[0] == tag[0] && at[1] == tag[1] && at[2] == tag[2]) {
            return 1;
        }
    }
    return 0;
}

/* 足した区画の入れ物を `box` に作り、大きさを返す。 */
static DWORD pack(void) {
    DWORD i, head = 32 + 4 * chunks;
    unsigned char *to = (unsigned char *)box;
    box[0] = 0x43425844;
    box[5] = 1;
    box[6] = head + filled;
    box[7] = chunks;
    for (i = 0; i < chunks; i++) {
        box[8 + i] = head + places[i];
    }
    for (i = 0; i < filled; i++) {
        to[head + i] = ((unsigned char *)bodies)[i];
    }
    seal(box);
    return box[6];
}

/* 足した区画に、足りなければ空の入力と出力の署名を足して、入れ物を作る。 */
static DWORD finish(void) {
    static const DWORD NONE[2] = {0, 8};
    if (!have("ISG")) {
        add("ISGN", NONE, 8);
    }
    if (!have("OSG")) {
        add("OSGN", NONE, 8);
    }
    return pack();
}

static void with_program(DWORD version) {
    DWORD program[2];
    program[0] = version;
    program[1] = 2;
    begin();
    add("SHEX", program, 8);
}

/* 作った入れ物の、版・機能レベル・要る機能・組の大きさだけを書く。 */
static void brief(const char *title, DWORD number) {
    void *made = NULL;
    DWORD level = 0xCCCCCCCC, sizes[3], result = D3DReflect(box, finish(), REFLECTION, &made);
    say(title);
    hex(number);
    say(" ->");
    hex(result);
    if (result == 0) {
        clear();
        CALL1(made, 3, desc);
        hex(desc[0]);
        hex(CALL1(made, 19, &level));
        hex(level);
        hex(CALL0(made, 21));
        hex(CALL3(made, 20, &sizes[0], &sizes[1], &sizes[2]));
        hex(sizes[0]);
        hex(sizes[1]);
        hex(sizes[2]);
        hex(CALL0(made, 2));
    }
    say("\r\n");
}

#endif
