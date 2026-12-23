/*
 * 絵の後が読み進められない区画で終わる GIF のデコーダーの測定: 絵の数と、無い番目の絵の答えと、前後の流れの位置を、区画ごとに書く。
 */
#include "wicmade.h"

static void *stream, *decoder;

/* 絵の後に続く、読み進められない区画。 */
static const unsigned char head_cut[] = {0x2c, 0, 0, 0, 0};
static const unsigned char table_cut[] = {0x2c, 0, 0, 0, 0, 1, 0, 1, 0, 0x80, 1, 2, 3};
static const unsigned char least_cut[] = {0x2c, 0, 0, 0, 0, 1, 0, 1, 0, 0};
static const unsigned char least_big[] = {0x2c, 0, 0, 0, 0, 1, 0, 1, 0, 0, 9, 2, 0x44, 1, 0, 0x3b};
static const unsigned char loop_bare[] = {0x21, 0xff, 11, 'N', 'E', 'T', 'S', 'C', 'A', 'P', 'E', '2', '.', '0', 0, 0x2c, 0, 0, 0, 0, 1, 0, 1, 0, 0, 2, 2, 0x44, 1, 0, 0x3b};
static const unsigned char loop_cut[] = {0x21, 0xff, 11, 'N', 'E', 'T', 'S'};
static const unsigned char gce_cut[] = {0x21, 0xf9, 4, 1};
static const unsigned char comment_cut[] = {0x21, 0xfe, 9, 1};
/* 回数の無い繰り返しの後の二か所 (0x2c を長さと見た先と、255 バイト先) に、幅の違う絵を置く。 */
static const unsigned char loop_land[300] = {0x21, 0xff, 11, 'N', 'E', 'T', 'S', 'C', 'A', 'P', 'E', '2', '.', '0', 0, 0x2c,
    [61] = 0x2c, [66] = 1, [68] = 1, [71] = 2, [72] = 2, [73] = 0x44, [74] = 1, [76] = 0x3b,
    [272] = 0x2c, [277] = 2, [279] = 1, [282] = 2, [283] = 2, [284] = 0x44, [285] = 1, [287] = 0x3b};
static const struct {
    const char *name;
    const unsigned char *bytes;
    DWORD size;
} tails[] = {
    {"head-cut", head_cut, sizeof head_cut},    {"table-cut", table_cut, sizeof table_cut}, {"least-cut", least_cut, sizeof least_cut},
    {"least-big", least_big, sizeof least_big}, {"loop-bare", loop_bare, sizeof loop_bare}, {"loop-cut", loop_cut, sizeof loop_cut},
    {"gce-cut", gce_cut, sizeof gce_cut},       {"comment-cut", comment_cut, sizeof comment_cut},
    {"loop-land", loop_land, sizeof loop_land},
};

/* 絵が shots 枚で、後が tails[which] の GIF。zeros は後の 0 の数。 */
static void open(DWORD shots, DWORD which, DWORD zeros) {
    DWORD size, i;
    const unsigned char *from = base(2, &size);
    len = 0;
    add(from, 25);
    for (i = 0; i < shots; i++) {
        add(shot, sizeof shot);
    }
    add(tails[which].bytes, tails[which].size);
    for (i = 0; i < zeros; i++) {
        made[len + i] = 0;
    }
    len += zeros;
    put("open ");
    put(tails[which].name);
    put(" shots=");
    put_hex(shots);
    put(" zeros=");
    put_hex(zeros);
    put("\r\n");
    CALL1(wic, NEW_STREAM, &stream);
    CALL2(stream, STREAM_FROM_MEMORY, made, len);
    SetLastError(MARK);
    at(stream, "decoder", CALL4(wic, DECODER_STREAM, stream, NULL, 0, &decoder));
}

static void counted(void) {
    DWORD count = FILLED;
    at(stream, "count", CALL1(decoder, DECODER_COUNT, &count));
    line("    count", count);
}

static void *got(DWORD number) {
    void *frame = FILL;
    DWORD size[2] = {FILLED, FILLED};
    line("  number", number);
    at(stream, "frame", CALL2(decoder, DECODER_FRAME, number, &frame));
    line("    out", placed(frame));
    if (placed(frame) != 1) {
        return NULL;
    }
    line("    references", references(frame));
    CALL2(frame, GET_SIZE, size, size + 1);
    line("    width", size[0]);
    SetLastError(MARK);
    return frame;
}

/* 絵の画素を写す。 */
static void copied(void *frame) {
    DWORD room[4] = {FILLED, FILLED, FILLED, FILLED};
    at(stream, "pixels", CALL4(frame, COPY_PIXELS, NULL, 4, 4, room));
    bytes("    room", room, 4);
    SetLastError(MARK);
}

/* 絵を取り、その絵の画素と大きさを読んで離す。一度に読めない長さのファイルの画素は写さない (写した後の位置は sake では読み手だけが知る)。 */
static void shown(DWORD number, int copies) {
    void *frame = got(number);
    if (frame == NULL) {
        return;
    }
    if (copies && len <= 4096) {
        copied(frame);
    }
    line("  release frame", RELEASE(frame));
    SetLastError(MARK);
}

/* 後の区画、0 の有無と絵の数と探す番目と先に絵を順に取るか、呼ぶ順の違うデコーダー。 */
static void tried(DWORD which, DWORD kind, DWORD order) {
    static const unsigned char orders[4][6] = {{0, 0, 2, 0, 3, 0}, {0, 2, 0, 2, 0, 3}, {3, 0, 3, 2, 0, 3}, {2, 3, 0, 2, 0, 0}};
    DWORD shots = 1 + (kind & 1), i, number = (kind & 4) != 0 ? 9 : shots;
    open(shots, which, (kind & 2) != 0 ? 9000 : 0);
    if (decoder == NULL) {
        RELEASE(stream);
        return;
    }
    if ((kind & 8) != 0) {
        for (i = 1; i < shots; i++) {
            shown(i, 0);
        }
    }
    for (i = 0; i < 6; i++) {
        if (orders[order][i] == 0) {
            shown(number, 0);
        } else if (orders[order][i] == 2) {
            shown(0, 1);
        } else {
            counted();
        }
    }
    line("  release decoder", RELEASE(decoder));
    decoder = NULL;
    RELEASE(stream);
}

void entry(void) {
    DWORD which, kind, order;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    for (which = 0; which < sizeof tails / sizeof *tails; which++) {
        for (kind = 0; kind < 16; kind++) {
            /* loop-land の無い番目を数える前に探すと、中身の無い絵になる (guest/wicphantom.c)。 */
            if ((kind & 4) != 0 && which == 8) {
                continue;
            }
            /* 0 を足すと切れなくなる区画には足さず、絵が一枚なら先に取る絵が無い。 */
            if (((kind & 2) != 0 && which != 3 && which != 4) || (kind & 9) == 8) {
                continue;
            }
            for (order = 0; order < 4; order++) {
                tried(which, kind, order);
            }
        }
    }
    ExitProcess(42);
}
