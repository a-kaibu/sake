/* GIF の 2 枚目以降の絵が引き継ぐ色の表と透過色、画面の大きさの書き直し。 */
#include "wicfile.h"

IMPORT HRESULT WINAPI CreateStreamOnHGlobal(HANDLE memory, int delete_on_release, void **stream);

#define ENCODER 8
#define ENC_INITIALIZE 3
#define ENC_CONTAINER 4
#define ENC_CONTEXTS 6
#define ENC_PALETTE 7
#define ENC_THUMBNAIL 8
#define ENC_PREVIEW 9
#define ENC_FRAME 10
#define ENC_COMMIT 11
#define ENC_METADATA 12
#define F_INITIALIZE 3
#define F_SIZE 4
#define F_RESOLUTION 5
#define F_FORMAT 6
#define F_CONTEXTS 7
#define F_PALETTE 8
#define F_THUMBNAIL 9
#define F_PIXELS 10
#define F_SOURCE 11
#define F_COMMIT 12
#define F_METADATA 13
#define NEW_PALETTE_SLOT 9

static const GUID BMP = {0x0af1d87e, 0xfcfe, 0x4188, {0xbd, 0xeb, 0xa7, 0x90, 0x64, 0x71, 0xcb, 0xe3}};

static unsigned char target[65536];
static unsigned char pixels[8192];
static void *stream, *encoder, *frame, *bag;

static DWORD position(void) {
    DWORD at[2] = {0xffffffffu, 0};
    if (stream != NULL) {
        CALL4(stream, STREAM_SEEK, 0, 0, 1, at);
    }
    return at[0];
}

static void called(const char *label, HRESULT hr) {
    DWORD error = GetLastError();
    put(label);
    put(" ");
    put_hex((DWORD)hr);
    if (error != MARK) {
        put(" error=");
        put_hex(error);
    }
    put(" at=");
    put_hex(position());
    put("\r\n");
    SetLastError(MARK);
}

static GUID format_of_code(DWORD code) {
    GUID format = WIC_FORMAT(0);
    format.data4[7] = (BYTE)code;
    return format;
}

static const GUID *container = &BMP;

static void clear(void) {
    fill(target, 0xee, sizeof target);
}

/* 流れ・エンコーダー・枠を作る。枠は初期化の前。 */
static void opened(void) {
    stream = encoder = frame = bag = NULL;
    clear();
    CALL1(wic, NEW_STREAM, &stream);
    CALL2(stream, STREAM_FROM_MEMORY, target, sizeof target);
    CALL3(wic, ENCODER, container, NULL, &encoder);
    CALL2(encoder, ENC_INITIALIZE, stream, 2);
    CALL2(encoder, ENC_FRAME, &frame, &bag);
    SetLastError(MARK);
}

static void closed(void) {
    if (bag != NULL) {
        RELEASE(bag);
    }
    if (frame != NULL) {
        RELEASE(frame);
    }
    if (encoder != NULL) {
        RELEASE(encoder);
    }
    if (stream != NULL) {
        RELEASE(stream);
    }
    stream = encoder = frame = bag = NULL;
}

static void file(void) {
    DWORD end = position();
    bytes(" file", target, end < sizeof target ? end : 0);
}

static void finish(void) {
    called(" framecommit", CALL0(frame, F_COMMIT));
    called(" commit", CALL0(encoder, ENC_COMMIT));
    file();
    closed();
}

static void start(const char *name) {
    put(name);
    put("\r\n");
}

static const GUID GIF = {0x1f8a5601, 0x7d4d, 0x4cbd, {0x9c, 0x82, 0x1b, 0xc8, 0xd4, 0xee, 0xb9, 0xa5}};

static void format_told(DWORD code) {
    GUID format = format_of_code(code);
    called(" format", CALL1(frame, F_FORMAT, &format));
    line(" chosen", format.data4[7]);
}

typedef unsigned short wchar_t;
typedef struct { DWORD type; unsigned short vt, cf; DWORD hint; wchar_t *name; BYTE clsid[16]; } OPTION;
IMPORT void WINAPI CoTaskMemFree(void *memory);

static void plain(const char *name) {
    start(name);
    container = &GIF;
    opened();
}

static void lines(DWORD w, DWORD h) {
    called(" pixels", CALL4(frame, F_PIXELS, h, w, w * h, pixels));
}

static void fill_pixels(DWORD colors) {
    DWORD i;
    for (i = 0; i < sizeof pixels; i++) {
        pixels[i] = (unsigned char)(i % colors);
    }
}

static void *made_palette(const DWORD *colors, DWORD count) {
    void *palette = NULL;
    CALL1(wic, NEW_PALETTE_SLOT, &palette);
    CALL2(palette, 4, colors, count);
    return palette;
}

static void next_frame(void) {
    void *second = NULL, *second_bag = NULL;
    called(" next", CALL2(encoder, ENC_FRAME, &second, &second_bag));
    RELEASE(frame);
    RELEASE(bag);
    frame = second;
    bag = second_bag;
}

/* 絵の局所の表は first と second の色 (0 は決めない)。global は始めの全体の表、later は 1 枚目の後の全体の表。 */
static const DWORD SETS[][4] = {
    {0, 0, 0, 0},
    {0xff000000, 0xffff0000, 0xff00ff00, 0xff0000ff},
    {0xffffffff, 0x00808080, 0xff0000ff, 0xff123456},
    {0xff654321, 0xffff00ff, 0xff00ffff, 0xffffff00},
    {0xff000000, 0x00ff0000, 0xff00ff00, 0xff0000ff},
    {0xff000000, 0xffff0000, 0x0000ff00, 0xff0000ff},
};

static void set_global(DWORD set) {
    void *palette = made_palette(SETS[set], 4);
    called(" global", CALL1(encoder, ENC_PALETTE, palette));
    RELEASE(palette);
}

static void one_frame(DWORD set, DWORD w, DWORD h) {
    called(" initialize", CALL1(frame, F_INITIALIZE, bag));
    called(" size", CALL2(frame, F_SIZE, w, h));
    format_told(0x04);
    if (set != 0) {
        void *palette = made_palette(SETS[set], 4);
        called(" palette", CALL1(frame, F_PALETTE, palette));
        RELEASE(palette);
    }
    lines(w, h);
}

static void frames(const char *name, DWORD global, DWORD later, DWORD first, DWORD second, DWORD third) {
    plain(name);
    fill_pixels(4);
    if (global) {
        set_global(global);
    }
    one_frame(first, 3, 2);
    called(" framecommit", CALL0(frame, F_COMMIT));
    if (later) {
        set_global(later);
    }
    next_frame();
    one_frame(second, 3, 2);
    if (third < 4) {
        called(" framecommit", CALL0(frame, F_COMMIT));
        next_frame();
        one_frame(third, 3, 2);
    }
    finish();
}

static void screen(const char *name, DWORD w, DWORD h, DWORD w2, DWORD h2, DWORD w3, DWORD h3) {
    plain(name);
    fill_pixels(4);
    one_frame(1, w, h);
    file();
    called(" framecommit", CALL0(frame, F_COMMIT));
    next_frame();
    one_frame(1, w2, h2);
    file();
    called(" framecommit", CALL0(frame, F_COMMIT));
    file();
    next_frame();
    one_frame(1, w3, h3);
    file();
    finish();
}

static void offset_screen(void) {
    plain("offset");
    closed();
    stream = encoder = frame = bag = NULL;
    clear();
    CALL1(wic, NEW_STREAM, &stream);
    CALL2(stream, STREAM_FROM_MEMORY, target, sizeof target);
    CALL4(stream, STREAM_SEEK, 16, 0, 0, NULL);
    CALL3(wic, ENCODER, &GIF, NULL, &encoder);
    CALL2(encoder, ENC_INITIALIZE, stream, 2);
    CALL2(encoder, ENC_FRAME, &frame, &bag);
    SetLastError(MARK);
    fill_pixels(4);
    one_frame(1, 5, 2);
    called(" framecommit", CALL0(frame, F_COMMIT));
    next_frame();
    one_frame(1, 2, 5);
    called(" framecommit", CALL0(frame, F_COMMIT));
    CALL4(stream, STREAM_SEEK, 0, 0, 0, NULL);
    called(" commit", CALL0(encoder, ENC_COMMIT));
    file();
    bytes(" all", target, 96);
    closed();
}

static void frame_palette(DWORD set) {
    void *palette = made_palette(SETS[set], 4);
    called(" palette", CALL1(frame, F_PALETTE, palette));
    RELEASE(palette);
}

/* 絵の色を決めた後、書く前に、全体か絵の色を替える。 */
static void before_writing(const char *name, DWORD global, DWORD frame_set, DWORD later_global, DWORD later_frame) {
    plain(name);
    fill_pixels(4);
    if (global) {
        set_global(global);
    }
    called(" initialize", CALL1(frame, F_INITIALIZE, bag));
    called(" size", CALL2(frame, F_SIZE, 3, 2));
    format_told(0x04);
    if (frame_set) {
        frame_palette(frame_set);
    }
    if (later_global) {
        set_global(later_global);
    }
    if (later_frame) {
        frame_palette(later_frame);
    }
    lines(3, 2);
    finish();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    frames("own-then-none", 2, 0, 1, 0, 4);
    frames("same-then-none", 1, 0, 1, 0, 4);
    frames("clear-then-none", 1, 0, 2, 0, 4);
    frames("none-then-later", 0, 3, 1, 0, 4);
    frames("two-then-none", 2, 0, 1, 3, 0);
    frames("none-none", 2, 0, 1, 0, 0);
    frames("shared-then-changed", 1, 2, 1, 0, 4);
    screen("screen", 5, 2, 2, 5, 3, 3);
    frames("own-shared-none", 2, 0, 1, 2, 0);
    frames("stale-is-global", 2, 1, 1, 0, 4);
    frames("own-later-none-none", 2, 3, 1, 0, 0);
    offset_screen();
    frames("shared-clear-then-none", 1, 0, 4, 0, 4);
    frames("clear-shared-none", 1, 0, 2, 1, 0);
    frames("shared-clear-shared-none", 1, 0, 4, 1, 0);
    frames("own-none-shared-clear", 1, 0, 3, 0, 4);
    frames("two-then-global-own", 2, 0, 5, 1, 0);
    frames("two-then-none-global", 2, 0, 5, 0, 4);
    frames("global-then-dropped", 2, 1, 0, 0, 4);
    frames("global-own-dropped", 2, 1, 0, 3, 0);
    frames("global-index-changed", 2, 5, 0, 0, 4);
    frames("global-index-changed-own", 2, 5, 1, 1, 4);
    before_writing("frame-then-global", 0, 5, 2, 0);
    before_writing("frame-twice", 1, 5, 0, 1);
    before_writing("global-twice", 2, 0, 1, 0);
    before_writing("global-only-twice", 2, 0, 5, 0);
    RELEASE(wic);
    ExitProcess(42);
}
