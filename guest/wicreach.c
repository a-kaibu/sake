/*
 * GIF と JPEG のデコーダーが、見出しを読むために流れのどこまでを読むかの測定。見出しの終わりが 4096 バイトの塊の境の前後に来るように、
 * 注釈を足したファイルをゲストの中で作り、作った後と絵を取った後の流れの位置を書く。元のファイルは wicstepfiles.h。
 */
#include "wicmeta.h"
#include "wicstepfiles.h"

/* 後に付ける、読まれないはずのバイトの数。 */
#define TAIL 9000

static unsigned char made[40000];
static DWORD len;

static void add(const unsigned char *from, DWORD count) {
    DWORD i;
    for (i = 0; i < count; i++) {
        made[len + i] = from[i];
    }
    len += count;
}

/* 合わせて total バイトの、一つ most バイトまでの JPEG の注釈。 */
static void add_marks(DWORD total, DWORD most) {
    while (total != 0) {
        DWORD size = total <= most ? total : total - most < 4 ? most - 4 : most, i;
        made[len] = 0xff;
        made[len + 1] = 0xfe;
        made[len + 2] = (unsigned char)((size - 2) >> 8);
        made[len + 3] = (unsigned char)(size - 2);
        for (i = 4; i < size; i++) {
            made[len + i] = 0x7a;
        }
        len += size;
        total -= size;
    }
}

/* 合わせて total バイトの、一つ 200 バイトまでの GIF の注釈。 */
static void add_notes(DWORD total) {
    while (total != 0) {
        DWORD size = total <= 200 ? total : total - 200 < 5 ? 195 : 200, i;
        made[len] = 0x21;
        made[len + 1] = 0xfe;
        made[len + 2] = (unsigned char)(size - 4);
        for (i = 3; i + 1 < size; i++) {
            made[len + i] = 0x7a;
        }
        made[len + size - 1] = 0;
        len += size;
        total -= size;
    }
}

static void at(void *stream, const char *what, HRESULT hr) {
    DWORD error = GetLastError(), place[2] = {FILLED, FILLED};
    put("  ");
    put(what);
    put("=");
    put_hex((DWORD)hr);
    if (error != MARK) {
        put(" error=");
        put_hex(error);
    }
    CALL4(stream, STREAM_SEEK, 0, 0, 1, place);
    put(" at=");
    put_hex(place[0]);
    put("\r\n");
    SetLastError(MARK);
}

static void tried(const char *name, DWORD edge) {
    void *stream = NULL, *decoder = NULL, *frame = NULL, *reader = NULL;
    DWORD count = 0, i, end = len;
    for (i = 0; i < TAIL; i++) {
        made[len + i] = 0;
    }
    len += TAIL;
    put(name);
    put(" edge=");
    put_hex(edge);
    put(" end=");
    put_hex(end);
    put("\r\n");
    CALL1(wic, NEW_STREAM, &stream);
    CALL2(stream, STREAM_FROM_MEMORY, made, len);
    SetLastError(MARK);
    at(stream, "decoder", CALL4(wic, DECODER_STREAM, stream, NULL, 0, &decoder));
    at(stream, "count", CALL1(decoder, DECODER_COUNT, &count));
    line("   count", count);
    at(stream, "frame", CALL2(decoder, DECODER_FRAME, 0, &frame));
    at(stream, "reader", CALL1(frame, FRAME_METADATA, &reader));
    RELEASE(reader);
    RELEASE(frame);
    RELEASE(decoder);
    RELEASE(stream);
}

static const unsigned char *base(DWORD number, DWORD *size) {
    DWORD i, start = 0;
    for (i = 0; i < number; i++) {
        start += files[i].size;
    }
    *size = files[number].size;
    return small + start;
}

/* 走査の見出しの終わりを edge に置いた JPEG。 */
static void jpeg(DWORD edge, DWORD most) {
    DWORD size, scan = 2;
    const unsigned char *from = base(1, &size);
    while (from[scan + 1] != 0xda) {
        scan += 2 + ((DWORD)from[scan + 2] << 8 | from[scan + 3]);
    }
    scan += 2 + ((DWORD)from[scan + 2] << 8 | from[scan + 3]);
    len = 0;
    add(from, 20);
    add_marks(edge - scan, most);
    add(from + 20, size - 20);
    tried(most == 1000 ? "jpeg-many" : "jpeg-one", edge);
}

/* 一つの絵。中身は一画素。 */
static const unsigned char shot[] = {0x2c, 0, 0, 0, 0, 1, 0, 1, 0, 0, 2, 2, 0x44, 1, 0};

/* 絵の見出しの終わりを edge に置いた GIF。second なら、一つ目の絵の後の注釈で二つ目の絵の見出しを置く。 */
static void gif(DWORD edge, int second) {
    static const unsigned char trailer[] = {0x3b};
    DWORD size;
    const unsigned char *from = base(2, &size);
    len = 0;
    add(from, 25);
    if (second) {
        add(shot, sizeof shot);
    }
    add_notes(edge - 10 - len);
    add(shot, sizeof shot);
    add(trailer, 1);
    tried(second ? "gif-second" : "gif-first", edge);
}

/* 塊の境に置く、GIF の作りの一つずつ。 */
static const unsigned char control[] = {0x21, 0xf9, 4, 0, 9, 0, 0, 0};
static const unsigned char repeats[] = {0x21, 0xff, 11, 'N', 'E', 'T', 'S', 'C', 'A', 'P', 'E', '2', '.', '0', 3, 1, 0, 0, 0};
static const unsigned char other[] = {0x21, 0xff, 11, 'M', 'I', 'N', 'E', ' ', 'O', 'W', 'N', '1', '.', '0', 3, 1, 0, 0, 2, 5, 6, 0};
static const unsigned char named[] = {0x21, 0xff, 5, 'S', 'H', 'O', 'R', 'T', 3, 1, 0, 0, 0};
static const unsigned char plain[] = {0x21, 1, 12, 0, 0, 0, 0, 1, 0, 1, 0, 8, 8, 1, 0, 2, 'h', 'i', 0};
static const unsigned char note[] = {0x21, 0xfe, 5, 'h', 'e', 'l', 'l', 'o', 3, 'y', 'o', 'u', 0};
static const unsigned char colored[] = {0x2c, 0, 0, 0, 0, 1, 0, 1, 0, 0x81, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 2, 2, 0x44, 1, 0};
static const struct {
    const char *name;
    const unsigned char *bytes;
    DWORD size;
} parts[] = {{"control", control, sizeof control}, {"repeats", repeats, sizeof repeats}, {"other", other, sizeof other}, {"named", named, sizeof named}, {"plain", plain, sizeof plain}, {"note", note, sizeof note}, {"colored", colored, sizeof colored}, {"shot", shot, sizeof shot}};

/* 一つの作りを edge から置いた GIF。 */
static void part(DWORD number, DWORD edge) {
    static const unsigned char trailer[] = {0x3b};
    DWORD size;
    const unsigned char *from = base(2, &size);
    len = 0;
    add(from, 25);
    add_notes(edge - len);
    add(parts[number].bytes, parts[number].size);
    add(shot, sizeof shot);
    add(trailer, 1);
    tried(parts[number].name, edge);
}

/* 作った後に初めてする一つのことごとの位置。二つ目の絵は 8193、三つ目の絵は 16385 の近く。 */
static void first(DWORD what) {
    static const char *const names[] = {"container", "palette", "frame 0", "frame 1", "frame 2", "frame 3", "count", "metadata", "preview", "size"};
    static const unsigned char trailer[] = {0x3b};
    void *stream = NULL, *decoder = NULL, *object = NULL;
    DWORD size, i;
    GUID guid;
    const unsigned char *from = base(2, &size);
    len = 0;
    add(from, 25);
    add(shot, sizeof shot);
    add_notes(8193 - len);
    add(shot, sizeof shot);
    add_notes(16385 - len);
    add(shot, sizeof shot);
    add(trailer, 1);
    for (i = 0; i < TAIL; i++) {
        made[len + i] = 0;
    }
    len += TAIL;
    put("first\r\n");
    CALL1(wic, NEW_STREAM, &stream);
    CALL2(stream, STREAM_FROM_MEMORY, made, len);
    SetLastError(MARK);
    at(stream, "decoder", CALL4(wic, DECODER_STREAM, stream, NULL, 0, &decoder));
    for (i = 0; i < 2; i++) {
        HRESULT hr;
        DWORD pair[2];
        object = NULL;
        if (what == 0) {
            hr = CALL1(decoder, DECODER_CONTAINER, &guid);
        } else if (what == 1) {
            void *palette = NULL;
            CALL1(wic, NEW_PALETTE, &palette);
            SetLastError(MARK);
            hr = CALL1(decoder, DECODER_PALETTE, palette);
            RELEASE(palette);
        } else if (what < 6) {
            hr = CALL2(decoder, DECODER_FRAME, what - 2, &object);
        } else if (what == 6) {
            hr = CALL1(decoder, DECODER_COUNT, pair);
        } else if (what == 7) {
            hr = CALL1(decoder, DECODER_METADATA, &object);
        } else if (what == 8) {
            hr = CALL1(decoder, DECODER_PREVIEW, &object);
        } else {
            CALL2(decoder, DECODER_FRAME, 0, &object);
            at(stream, "frame", 0);
            hr = CALL2(object, GET_SIZE, pair, pair + 1);
        }
        at(stream, names[what], hr);
        if (object != NULL && what != 8) {
            if (what == 7) {
                static const WCHAR name[] = {'/', 'l', 'o', 'g', 's', 'c', 'r', 'd', 'e', 's', 'c', '/', 'W', 'i', 'd', 't', 'h', 0};
                at(stream, "get", CALL2(object, READER_GET, name, NULL));
            }
            RELEASE(object);
        }
    }
    at(stream, "frame 1", CALL2(decoder, DECODER_FRAME, 1, &object));
    RELEASE(object);
    at(stream, "count", CALL1(decoder, DECODER_COUNT, &size));
    if (what != 5) {
        at(stream, "frame 3", CALL2(decoder, DECODER_FRAME, 3, &object));
        at(stream, "count", CALL1(decoder, DECODER_COUNT, &size));
    }
    RELEASE(decoder);
    RELEASE(stream);
}

void entry(void) {
    static const signed char near[] = {-40, -11, -10, -9, -1, 0, 1, 2, 4, 5, 6, 40};
    DWORD k, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    for (k = 1; k < 4; k++) {
        for (i = 0; i < sizeof near; i++) {
            DWORD edge = k * 4096 + (DWORD)(int)near[i];
            jpeg(edge, 1000);
            jpeg(edge, 60000);
            gif(edge, 0);
            gif(edge, 1);
        }
    }
    for (k = 0; k < sizeof parts / sizeof *parts; k++) {
        for (i = 0; i < parts[k].size + 3; i++) {
            part(k, 4097 - i);
        }
    }
    for (k = 0; k < 10; k++) {
        first(k);
    }
    RELEASE(wic);
    ExitProcess(42);
}
