/* WriteSource にパレットの形式の絵を渡した書き出し。同じ深さの索引、色の形式への変換、JPEG、SetPalette の優先を測る。 */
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

static const GUID BMP = {0x0af1d87e, 0xfcfe, 0x4188, {0xbd, 0xeb, 0xa7, 0x90, 0x64, 0x71, 0xcb, 0xe3}};

static unsigned char target[4096];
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

static const GUID PNG = {0x1b7cfaf4, 0x713f, 0x473c, {0xbb, 0xcd, 0x61, 0x37, 0x42, 0x5f, 0xae, 0xaf}};
static const GUID JPG = {0x19e4a5aa, 0x5662, 0x4fc5, {0xa0, 0xc0, 0x17, 0x58, 0x02, 0x8e, 0x10, 0x57}};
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

#define NEW_PALETTE 9

static void *indexed(DWORD code, DWORD bits, const DWORD *colors, DWORD count) {
    void *source = bitmap_of(code, 5, 3, bits), *palette = NULL;
    CALL1(wic, NEW_PALETTE, &palette);
    CALL2(palette, 4, colors, count);
    CALL1(source, 9, palette);
    RELEASE(palette);
    return source;
}

static void *palette_of(const DWORD *colors, DWORD count) {
    void *palette = NULL;
    CALL1(wic, NEW_PALETTE, &palette);
    CALL2(palette, 4, colors, count);
    return palette;
}

static void run(const char *name, void *source, DWORD which, DWORD code, void *palette) {
    static const GUID *const CONTAINERS[] = {&BMP, &PNG, &JPG};
    container = CONTAINERS[which];
    start(name);
    line("container", which);
    line("to", code);
    framed(code == 0 ? 0 : 2, code, 0, 0);
    if (palette != NULL) {
        called(" palette", CALL1(frame, F_PALETTE, palette));
    }
    source_written(source, NULL);
    finish();
}

static const DWORD GRAYS[] = {0xff000000, 0xff404040, 0xff808080, 0xffffffff};
static const DWORD MIXED[] = {0xff112233, 0x80445566, 0x00778899, 0xffaabbcc};

/* 源の絵の番号は 0 から 3 で、`high` なら上の方の番号も混ぜる。 */
static void numbered(int high) {
    DWORD i;
    for (i = 0; i < sizeof samples; i++) {
        samples[i] = (unsigned char)(high ? i * 53 + 7 : (i * 7 + i / 3) & 3);
    }
}

static void every(const char *name, void *source, DWORD own) {
    DWORD i;
    for (i = 0; i < 3; i++) {
        run(name, source, i, 0, NULL);
    }
    for (i = 0; i < 2; i++) {
        run(name, source, i, 0x0c, NULL);
        run(name, source, i, 0x0f, NULL);
        run(name, source, i, own, NULL);
    }
}

void entry(void) {
    void *source, *other;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    numbered(0);
    source = indexed(0x04, 8, MIXED, 4);
    every("idx8", source, 0x04);
    other = palette_of(GRAYS, 4);
    run("set", source, 0, 0, other);
    run("set", source, 1, 0, other);
    RELEASE(other);
    RELEASE(source);
    source = indexed(0x04, 8, GRAYS, 4);
    every("gray", source, 0x04);
    RELEASE(source);
    numbered(1);
    source = indexed(0x04, 8, MIXED, 4);
    every("beyond", source, 0x04);
    RELEASE(source);
    source = indexed(0x03, 4, MIXED, 4);
    every("idx4", source, 0x03);
    RELEASE(source);
    source = indexed(0x01, 1, MIXED, 2);
    every("idx1", source, 0x01);
    RELEASE(source);
    source = indexed(0x02, 2, MIXED, 3);
    run("idx2", source, 1, 0, NULL);
    run("idx2", source, 1, 0x0c, NULL);
    run("idx2", source, 2, 0, NULL);
    RELEASE(source);
    RELEASE(wic);
    ExitProcess(42);
}
