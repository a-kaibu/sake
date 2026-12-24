/*
 * 絵の数を数える前後に、無い番目の絵を探した GIF のデコーダーの測定: 答えと、前後の流れの位置を、絵の後の作りごとに書く。
 */
#include "wicmade.h"

static void *stream, *decoder;

/* 絵が shots 枚の GIF。mark は絵の後のバイトで、負なら絵の後で終わる。 */
static void open(DWORD shots, int mark, DWORD tail) {
    DWORD size, i;
    const unsigned char *from = base(2, &size);
    unsigned char last = (unsigned char)mark;
    len = 0;
    add(from, 25);
    for (i = 0; i < shots; i++) {
        add(shot, sizeof shot);
    }
    if (mark >= 0) {
        add(&last, 1);
    }
    for (i = 0; i < tail; i++) {
        made[len + i] = 0;
    }
    len += tail;
    put("open shots=");
    put_hex(shots);
    put(" mark=");
    put_hex((DWORD)mark);
    put(" tail=");
    put_hex(tail);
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
    line("  number", number);
    at(stream, "frame", CALL2(decoder, DECODER_FRAME, number, &frame));
    line("    out", placed(frame));
    if (placed(frame) != 1) {
        return NULL;
    }
    line("    references", references(frame));
    SetLastError(MARK);
    return frame;
}

/* 絵のメソッドを一つ呼ぶ。 */
static void method(void *frame, DWORD what) {
    static const char *const names[] = {"size", "format", "resolution", "palette", "pixels", "metadata", "contexts", "thumbnail", "query"};
    DWORD room[4] = {FILLED, FILLED, FILLED, FILLED}, count = FILLED;
    void *object = FILL, *palette = NULL;
    HRESULT hr;
    if (what == 0) {
        hr = CALL2(frame, GET_SIZE, room, room + 1);
    } else if (what == 1) {
        hr = CALL1(frame, GET_FORMAT, room);
    } else if (what == 2) {
        hr = CALL2(frame, GET_RESOLUTION, room, room + 2);
    } else if (what == 3) {
        CALL1(wic, NEW_PALETTE, &palette);
        SetLastError(MARK);
        hr = CALL1(frame, COPY_PALETTE, palette);
        RELEASE(palette);
    } else if (what == 4) {
        hr = CALL4(frame, COPY_PIXELS, NULL, 4, 4, room);
    } else if (what == 5) {
        hr = CALL1(frame, FRAME_METADATA, &object);
    } else if (what == 6) {
        hr = CALL3(frame, FRAME_CONTEXTS, 0, NULL, &count);
    } else if (what == 7) {
        hr = CALL1(frame, FRAME_THUMBNAIL, &object);
    } else {
        hr = QUERY(frame, &IID_SOURCE, &object);
    }
    at(stream, names[what], hr);
    bytes("    room", room, 16);
    line("    count", count);
    line("    out", placed(object));
    if (placed(object) == 1) {
        if (what == 5) {
            static const WCHAR name[] = {'/', 'i', 'm', 'g', 'd', 'e', 's', 'c', '/', 'W', 'i', 'd', 't', 'h', 0};
            void *names = FILL;
            WCHAR *one = NULL;
            DWORD value[4] = {0, 0, 0, 0};
            at(stream, "get", CALL2(object, READER_GET, name, value));
            bytes("    value", value, 16);
            at(stream, "names", CALL1(object, READER_ENUM, &names));
            if (placed(names) == 1) {
                at(stream, "next", CALL3(names, ENUM_NEXT, 1, &one, NULL));
                if (one != NULL) {
                    put("    ");
                    put_wide(one);
                    put("\r\n");
                    CoTaskMemFree(one);
                }
                RELEASE(names);
            }
        }
        RELEASE(object);
    }
    SetLastError(MARK);
}

/* 絵を取り、その絵の画素と大きさを読んで離す。一度に読めない長さのファイルの画素は写さない (写した後の位置は sake では読み手だけが知る)。 */
static void shown(DWORD number, int copies) {
    void *frame = got(number);
    if (frame == NULL) {
        return;
    }
    if (copies && len <= 4096) {
        method(frame, 4);
        method(frame, 0);
    }
    line("  release frame", RELEASE(frame));
    SetLastError(MARK);
}

/* 絵の後の印、後のバイトの有無、絵の数、探す番目、先に絵を順に取るか、呼ぶ順の違うデコーダー。 */
static void tried(int mark, DWORD kind, DWORD order) {
    static const unsigned char orders[4][6] = {{0, 0, 2, 0, 3, 0}, {0, 2, 0, 2, 0, 3}, {0, 3, 0, 2, 3, 0}, {0, 2, 3, 0, 2, 0}};
    DWORD shots = 1 + (kind & 1), i, number = (kind & 4) != 0 ? 9 : shots;
    open(shots, mark, (kind & 2) != 0 ? 9000 : 0);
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
    RELEASE(stream);
}

void entry(void) {
    static const int marks[] = {0x3b, 0x77, -1};
    DWORD k, i, n;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    for (k = 0; k < 3; k++) {
        for (i = 0; i < 16; i++) {
            /* 途中の絵を飛ばして終わりの印に着くと、Windows は中身の無い絵を返す (docs/measured/windowscodecs.md)。 */
            if (k == 0 && (i & 9) == 1) {
                continue;
            }
            for (n = 0; n < 4; n++) {
                tried(marks[k], i, n);
            }
        }
    }
    /* NULL の出力先の後。 */
    open(1, 0x3b, 0);
    at(stream, "nothing", CALL2(decoder, DECODER_FRAME, 1, NULL));
    counted();
    shown(1, 0);
    RELEASE(decoder);
    RELEASE(stream);
    RELEASE(wic);
    ExitProcess(42);
}
