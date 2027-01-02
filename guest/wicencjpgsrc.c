/* IWICBitmapFrameEncode::WriteSource の JPEG: WIC のビットマップを源にした書き出し。大きさ・形式・解像度の引き継ぎ、矩形、形式の変換、
 * 誤った呼び出しの答えを測る。 */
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

static const GUID JPEG = {0x19e4a5aa, 0x5662, 0x4fc5, {0xa0, 0xc0, 0x17, 0x58, 0x02, 0x8e, 0x10, 0x57}};

static unsigned char target[1024];
static unsigned char pixels[256];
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

static void clear(void) {
    fill(target, 0xee, sizeof target);
}

/* 流れ・エンコーダー・枠を作る。枠は初期化の前。 */
static void opened(void) {
    stream = encoder = frame = bag = NULL;
    clear();
    CALL1(wic, NEW_STREAM, &stream);
    CALL2(stream, STREAM_FROM_MEMORY, target, sizeof target);
    CALL3(wic, ENCODER, &JPEG, NULL, &encoder);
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

static HRESULT write_lines(DWORD lines, DWORD stride, DWORD size) {
    return CALL4(frame, F_PIXELS, lines, stride, size, pixels);
}

static void start(const char *name) {
    put(name);
    put("\r\n");
}

static unsigned char samples[1024];

/* 大きさ w x h、形式 code の WIC のビットマップ。dpi が 0 でなければ解像度を決める。 */
static void *bitmap_of(DWORD code, DWORD w, DWORD h, DWORD bits) {
    GUID format = format_of_code(code);
    DWORD stride = (w * bits + 7) / 8;
    void *made = NULL;
    CALL7(wic, NEW_BITMAP_MEMORY, w, h, &format, stride, stride * h, samples, &made);
    return made;
}

static void source_written(void *source, const int *rect) {
    SetLastError(MARK);
    called(" source", CALL2(frame, F_SOURCE, source, rect));
}

/* set: 1 は大きさ (fw, fh)、2 は形式 code。 */
static void framed(DWORD set, DWORD code, DWORD fw, DWORD fh) {
    GUID format = format_of_code(code);
    opened();
    CALL1(frame, F_INITIALIZE, bag);
    if (set & 1) {
        CALL2(frame, F_SIZE, fw, fh);
    }
    if (set & 2) {
        CALL1(frame, F_FORMAT, &format);
    }
    SetLastError(MARK);
}

typedef struct {
    DWORD code, bits;
} KIND;
/* パレットの無い形式。 */
static const KIND KINDS[] = {{0x05, 1}, {0x06, 2}, {0x07, 4}, {0x08, 8}, {0x09, 16}, {0x0a, 16}, {0x0b, 16}, {0x0c, 24}, {0x0d, 24}, {0x0e, 32}, {0x0f, 32}, {0x10, 32}, {0x15, 48}, {0x16, 64}};
static const DWORD TARGET_CODES[] = {0x0c, 0x0f};

static void converted(void) {
    DWORD i, j;
    for (i = 0; i < sizeof KINDS / sizeof *KINDS; i++) {
        void *source = bitmap_of(KINDS[i].code, 3, 2, KINDS[i].bits);
        start("own");
        line("from", KINDS[i].code);
        framed(0, 0, 0, 0);
        source_written(source, NULL);
        finish();
        /* 灰色と 48・64 ビットの源は、同じ形式へ書くだけ。 */
        for (j = 0; j < sizeof TARGET_CODES / sizeof *TARGET_CODES && KINDS[i].code >= 0x09 && KINDS[i].code <= 0x10 && KINDS[i].code != 0x0b; j++) {
            line("to", TARGET_CODES[j]);
            framed(3, TARGET_CODES[j], 3, 2);
            source_written(source, NULL);
            finish();
        }
        RELEASE(source);
    }
}

static void shaped(const char *name, DWORD set, DWORD fw, DWORD fh, const int *rect) {
    void *source = bitmap_of(0x0c, 5, 4, 24);
    start(name);
    framed(set, 0x0c, fw, fh);
    source_written(source, rect);
    finish();
    RELEASE(source);
}

static void shapes(void) {
    static const int whole[] = {0, 0, 5, 4}, part[] = {1, 1, 2, 2}, lines[] = {0, 1, 5, 2}, outside[] = {4, 0, 3, 2}, beyond[] = {0, 3, 5, 2}, empty[] = {0, 0, 0, 0}, flat[] = {0, 0, 5, 0}, wider[] = {0, 0, 6, 4}, negative[] = {-1, 0, 5, 4}, thin[] = {1, 0, 4, 4};
    shaped("all", 3, 5, 4, NULL);
    shaped("rect-whole", 3, 5, 4, whole);
    shaped("no-size", 2, 0, 0, NULL);
    shaped("no-format", 1, 5, 4, NULL);
    shaped("part", 3, 2, 2, part);
    shaped("no-size-part", 2, 0, 0, part);
    shaped("neither-part", 0, 0, 0, part);
    shaped("source-wider", 3, 3, 4, NULL);
    shaped("source-taller", 3, 5, 2, NULL);
    shaped("source-narrower", 3, 6, 4, NULL);
    shaped("source-shorter", 3, 5, 6, NULL);
    shaped("lines", 3, 5, 4, lines);
    shaped("outside", 3, 3, 2, outside);
    shaped("beyond", 3, 5, 4, beyond);
    shaped("beyond-one", 3, 5, 1, beyond);
    shaped("empty", 3, 5, 4, empty);
    shaped("flat", 3, 5, 4, flat);
    shaped("no-size-empty", 2, 0, 0, empty);
    shaped("rect-wider", 3, 5, 4, wider);
    shaped("no-size-wider", 2, 0, 0, wider);
    shaped("negative", 3, 5, 4, negative);
    shaped("thin", 3, 5, 4, thin);
}

static void sequences(void) {
    static const int top[] = {0, 0, 5, 1}, two[] = {0, 2, 5, 2};

    void *source = bitmap_of(0x0c, 5, 4, 24), *other = bitmap_of(0x0f, 5, 4, 32), *converter = NULL, *clipper = NULL;
    DWORD i;
    start("halves");
    framed(3, 0x0c, 5, 4);
    source_written(source, top);
    source_written(source, top);
    source_written(source, two);
    source_written(source, NULL);
    source_written(source, NULL);
    source_written(source, top);
    finish();
    start("mixed-sources");
    framed(0, 0, 0, 0);
    source_written(source, two);
    source_written(other, NULL);
    finish();
    start("pixels-then-source");
    framed(3, 0x0c, 5, 4);
    called(" pixels", write_lines(1, 16, 16));
    source_written(source, NULL);
    finish();
    start("source-then-pixels");
    framed(0, 0, 0, 0);
    source_written(source, top);
    called(" pixels", write_lines(1, 16, 16));
    finish();
    start("resolution-set");
    framed(3, 0x0c, 5, 4);
    CALL4(frame, F_RESOLUTION, 0, 0x40580000, 0, 0x40520000);
    source_written(source, NULL);
    finish();
    start("resolution-of-source");
    CALL4(other, 10, 0, 0x406c0000, 0, 0x40620000);
    framed(0, 0, 0, 0);
    source_written(other, NULL);
    finish();
    start("resolution-zero");
    CALL4(other, 10, 0, 0, 0, 0);
    framed(0, 0, 0, 0);
    source_written(other, NULL);
    finish();
    start("null-source");
    framed(3, 0x0c, 5, 4);
    source_written(NULL, NULL);
    finish();
    start("unready-source");
    CALL1(wic, NEW_CONVERTER, &converter);
    framed(3, 0x0c, 5, 4);
    source_written(converter, NULL);
    finish();
    start("clipped-source");
    CALL1(wic, NEW_CLIPPER, &clipper);
    CALL2(clipper, INITIALIZE, source, two);
    framed(0, 0, 0, 0);
    source_written(clipper, NULL);
    finish();
    start("uninitialized");
    opened();
    source_written(source, NULL);
    finish();
    start("committed");
    framed(0, 0, 0, 0);
    source_written(source, NULL);
    CALL0(frame, F_COMMIT);
    source_written(source, NULL);
    source_written(NULL, NULL);
    finish();
    start("size-twice");
    framed(0, 0, 0, 0);
    source_written(source, top);
    called(" size", CALL2(frame, F_SIZE, 5, 4));
    {
        GUID g = format_of_code(0x0c);
        called(" format", CALL1(frame, F_FORMAT, &g));
    }
    finish();
    for (i = 0; i < 2; i++) {
        start("refused-then");
        framed(0, 0, 0, 0);
        if (i == 0) {
            static const int empty[] = {0, 0, 0, 0};
            source_written(source, empty);
        } else {
            static const int outside[] = {4, 0, 3, 2};
            source_written(source, outside);
        }
        source_written(other, NULL);
        finish();
    }
    RELEASE(clipper);
    RELEASE(converter);
    RELEASE(other);
    RELEASE(source);
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    for (i = 0; i < sizeof samples; i++) {
        samples[i] = (unsigned char)(i * 53 + 7);
    }
    for (i = 0; i < sizeof pixels; i++) {
        pixels[i] = (unsigned char)(i * 37 + 11);
    }
    converted();
    shapes();
    sequences();
    RELEASE(wic);
    ExitProcess(42);
}
