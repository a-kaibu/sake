/* GIF のエンコーダーの全体と絵の色の表、透過色、表より大きい番号、大きさと解像度の上限。 */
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
static const DWORD COLORS[] = {0xff000000, 0xffff0000, 0xff00ff00, 0xff0000ff, 0xffffffff, 0x00123456, 0xff808080, 0x80abcdef};

static void *palette_of(DWORD count) {
    void *palette = NULL;
    CALL1(wic, NEW_PALETTE_SLOT, &palette);
    CALL2(palette, 4, COLORS, count);
    return palette;
}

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

/* 大きさ w x h の絵を、色 colors 個のパレット (0 は無し) で書けるまで進める。 */
static void set_up(DWORD w, DWORD h, DWORD colors) {
    void *palette = colors ? palette_of(colors) : NULL;
    called(" initialize", CALL1(frame, F_INITIALIZE, bag));
    called(" size", CALL2(frame, F_SIZE, w, h));
    format_told(0x04);
    if (palette != NULL) {
        called(" palette", CALL1(frame, F_PALETTE, palette));
        RELEASE(palette);
    }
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

static void compared(const char *name, const DWORD *global, DWORD global_count, const DWORD *local, DWORD local_count) {
    void *a = made_palette(global, global_count), *b = made_palette(local, local_count);
    plain(name);
    fill_pixels(2);
    called(" global", CALL1(encoder, ENC_PALETTE, a));
    set_up(3, 2, 0);
    called(" palette", CALL1(frame, F_PALETTE, b));
    lines(3, 2);
    finish();
    RELEASE(a);
    RELEASE(b);
}

static void one_value(DWORD value) {
    void *palette = palette_of(4);
    DWORD i;
    plain("range");
    line("value", value);
    for (i = 0; i < 6; i++) {
        pixels[i] = (unsigned char)(i == 4 ? value : i % 4);
    }
    set_up(3, 2, 4);
    lines(3, 2);
    finish();
    RELEASE(palette);
}

static void shared_tables(void) {
    static const DWORD BASE[] = {0xff000000, 0xffff0000, 0xff00ff00, 0xff000000};
    static const DWORD ALPHA[] = {0xff000000, 0x80ff0000, 0xff00ff00, 0xff000000};
    static const DWORD CLEAR[] = {0xff000000, 0x00ff0000, 0xff00ff00, 0xff000000};
    static const DWORD ZERO[] = {0xff000000, 0xffff0000, 0xff00ff00, 0x00000000};
    static const DWORD G1[] = {0xff000000, 0x00ff0000, 0xff00ff00, 0xff000000};
    static const DWORD L2[] = {0xff000000, 0xffff0000, 0x0000ff00, 0xff000000};
    static const DWORD OTHER[] = {0xffffffff, 0xff808080, 0xff0000ff};
    static const DWORD OTHER3[] = {0xffffffff, 0xff808080, 0x000000ff};
    static const DWORD G0[] = {0xff000000, 0xffff0000, 0xff00ff00, 0x00ffffff};
    compared("alpha", BASE, 4, ALPHA, 4);
    compared("clear-local", BASE, 4, CLEAR, 4);
    compared("clear-global-only", CLEAR, 4, BASE, 4);
    compared("shorter", BASE, 4, BASE, 3);
    compared("longer", BASE, 3, BASE, 4);
    compared("padded", ZERO, 4, ZERO, 3);
    plain("dpi-one-side");
    set_up(3, 2, 4);
    called(" x-zero", CALL4(frame, F_RESOLUTION, 0, 0, 0, 0x40580000));
    called(" y-zero", CALL4(frame, F_RESOLUTION, 0, 0x40580000, 0, 0));
    called(" y-minus-zero", CALL4(frame, F_RESOLUTION, 0, 0x40580000, 0, 0x80000000));
    called(" tiny", CALL4(frame, F_RESOLUTION, 1, 0, 1, 0));
    lines(3, 1);
    called(" written", CALL4(frame, F_RESOLUTION, 0, 0x40580000, 0, 0x40580000));
    closed();
    compared("own-global-clear", G1, 4, OTHER, 3);
    compared("own-both-clear", G1, 4, OTHER3, 3);
    compared("shared-both-clear", G1, 4, L2, 4);
    compared("shared-both-clear-swapped", L2, 4, G1, 4);
    compared("own-high-index", G0, 4, OTHER, 2);
}

static void limits(void) {
    static const DWORD LOWS[] = {0, 0, 0, 0, 0, 0, 0};
    static const DWORD HIGHS[] = {0x3f847ae1, 0x39b4484b, 0x3a000000, 0x36a00000, 0x36900000, 0x38100000, 0x2d3b0000};
    void *palette, *other = NULL, *other_bag = NULL;
    DWORD i;
    palette = palette_of(4);
    one_value(4);
    one_value(9);
    one_value(255);
    plain("sizes");
    called(" initialize", CALL1(frame, F_INITIALIZE, bag));
    called(" 65536", CALL2(frame, F_SIZE, 65536, 1));
    called(" 65535", CALL2(frame, F_SIZE, 65535, 65535));
    called(" 70000h", CALL2(frame, F_SIZE, 1, 70000));
    closed();
    plain("tiny");
    called(" initialize", CALL1(frame, F_INITIALIZE, bag));
    for (i = 0; i < 7; i++) {
        line("high", HIGHS[i]);
        called(" resolution", CALL4(frame, F_RESOLUTION, LOWS[i], HIGHS[i], LOWS[i], HIGHS[i]));
    }
    closed();
    start("unopened");
    stream = encoder = NULL;
    clear();
    CALL1(wic, NEW_STREAM, &stream);
    CALL2(stream, STREAM_FROM_MEMORY, target, sizeof target);
    CALL3(wic, ENCODER, &GIF, NULL, &encoder);
    SetLastError(MARK);
    called(" global", CALL1(encoder, ENC_PALETTE, palette));
    called(" global-null", CALL1(encoder, ENC_PALETTE, NULL));
    called(" frame", CALL2(encoder, ENC_FRAME, &other, &other_bag));
    called(" commit", CALL0(encoder, ENC_COMMIT));
    called(" initialize", CALL2(encoder, ENC_INITIALIZE, stream, 2));
    called(" frame", CALL2(encoder, ENC_FRAME, &frame, &bag));
    set_up(3, 2, 0);
    fill_pixels(4);
    lines(3, 2);
    called(" framecommit", CALL0(frame, F_COMMIT));
    called(" commit", CALL0(encoder, ENC_COMMIT));
    called(" global-committed", CALL1(encoder, ENC_PALETTE, palette));
    file();
    closed();
    RELEASE(palette);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    shared_tables();
    limits();
    RELEASE(wic);
    ExitProcess(42);
}
