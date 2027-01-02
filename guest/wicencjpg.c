/* IWICBitmapEncoder の JPEG: 画素を直接書いて保存する形。書き出したファイルのバイト、形式の選ばれ方、誤った順の呼び出しの答え、
 * 流れの位置と区切り、参照の数を測る。 */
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
#define F_COMMIT 12
#define F_METADATA 13

static const GUID JPEG = {0x19e4a5aa, 0x5662, 0x4fc5, {0xa0, 0xc0, 0x17, 0x58, 0x02, 0x8e, 0x10, 0x57}};
static const GUID IID_ENCODER = {0x00000103, 0xa8f2, 0x4877, {0xba, 0x0a, 0xfd, 0x2b, 0x66, 0x45, 0xfb, 0x94}};
static const GUID IID_ENCODE = {0x00000105, 0xa8f2, 0x4877, {0xba, 0x0a, 0xfd, 0x2b, 0x66, 0x45, 0xfb, 0x94}};
static const GUID IID_BAG = {0x22f55882, 0x280b, 0x11d0, {0xa8, 0xa9, 0x00, 0xa0, 0xc9, 0x0c, 0x20, 0x04}};
static const GUID MICROSOFT = {0xf0e749ca, 0xedef, 0x4589, {0xa7, 0x3a, 0xee, 0x0e, 0x62, 0x6a, 0x2a, 0x2b}};
static const GUID NOTHING = {1, 2, 3, {4, 5, 6, 7, 8, 9, 10, 11}};
static const GUID OTHERS[] = {
    {0x49ca140e, 0xcab6, 0x493b, {0x9d, 0xdf, 0x60, 0x18, 0x7c, 0x37, 0x53, 0x2a}},
    {0xa1182111, 0x186d, 0x4d42, {0xbc, 0x6a, 0x9c, 0x83, 0x03, 0xa8, 0xdf, 0xf9}},
    {0xe6cd0116, 0xeeba, 0x4161, {0xaa, 0x85, 0x27, 0xdd, 0x9f, 0xb3, 0xa8, 0x95}},
    {0xa5022b24, 0x7109, 0x443b, {0x99, 0x48, 0x25, 0xb6, 0xed, 0x8f, 0x39, 0xfd}},
    {0x1339f224, 0x6bfe, 0x4c3e, {0x93, 0x02, 0xe4, 0xf3, 0xa6, 0xd0, 0xca, 0x2a}},
    {0xa884022a, 0xaf13, 0x4c16, {0xb7, 0x46, 0x61, 0x9b, 0xf6, 0x18, 0xb8, 0x78}},
    {0x05ec7c2b, 0xf1e6, 0x4961, {0xad, 0x46, 0xe1, 0xcc, 0x81, 0x0a, 0x87, 0xd2}},
    {0xf5c7ad2d, 0x6a8d, 0x43dd, {0xa7, 0xa8, 0xa2, 0x99, 0x35, 0x26, 0x1a, 0xe9}},
    {0x837d6738, 0x208a, 0x43e0, {0x89, 0x95, 0x79, 0xab, 0x74, 0x40, 0x74, 0x02}},
    {0x356de33c, 0x54d2, 0x4a23, {0xbb, 0x04, 0x9b, 0x7b, 0xf9, 0xb1, 0xd4, 0x2d}},
    {0x4c9c9f45, 0x1d89, 0x4e31, {0x9b, 0xc7, 0x69, 0x34, 0x3a, 0x0d, 0xca, 0x69}},
    {0x3cc4a650, 0xa527, 0x4d37, {0xa9, 0x16, 0x31, 0x42, 0xc7, 0xeb, 0xed, 0xba}},
    {0xb8145053, 0x2116, 0x49f0, {0x88, 0x35, 0xed, 0x84, 0x4b, 0x20, 0x5c, 0x51}},
    {0x91b4db54, 0x2df9, 0x42f0, {0xb4, 0x49, 0x29, 0x09, 0xbb, 0x3d, 0xf8, 0x8e}},
    {0x9c215c5d, 0x1acc, 0x4f0e, {0xa4, 0xbc, 0x70, 0xfb, 0x3a, 0xe8, 0xfd, 0x28}},
    {0xff95ba6e, 0x11e0, 0x4263, {0xbb, 0x45, 0x01, 0x72, 0x1f, 0x34, 0x60, 0xa4}},
    {0x25238d72, 0xfcf9, 0x4522, {0xb5, 0x14, 0x55, 0x78, 0xe5, 0xad, 0x55, 0xe0}},
    {0x1562ff7c, 0xd352, 0x46f9, {0x97, 0x9e, 0x42, 0x97, 0x6b, 0x79, 0x22, 0x46}},
    {0xe605a384, 0xb468, 0x46ce, {0xbb, 0x2e, 0x36, 0xf1, 0x80, 0xe6, 0x43, 0x13}},
    {0x8c518e8e, 0xa4ec, 0x468b, {0xae, 0x70, 0xc9, 0xa3, 0x5a, 0x9c, 0x55, 0x30}},
    {0xe3fed78f, 0xe8db, 0x4acf, {0x84, 0xc1, 0xe9, 0x7f, 0x61, 0x36, 0xb3, 0x27}},
    {0xd98c6b95, 0x3efe, 0x47d6, {0xbb, 0x25, 0xeb, 0x17, 0x48, 0xab, 0x0c, 0xf1}},
    {0x00de6b9a, 0xc101, 0x434b, {0xb5, 0x02, 0xd0, 0x16, 0x5e, 0xe1, 0x12, 0x2c}},
    {0x58ad26c2, 0xc623, 0x4d9d, {0xb3, 0x20, 0x38, 0x7e, 0x49, 0xf8, 0xc4, 0x42}}};

static unsigned char target[4096];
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

static void ready(DWORD code, DWORD w, DWORD h) {
    GUID format = format_of_code(code);
    CALL1(frame, F_INITIALIZE, bag);
    CALL2(frame, F_SIZE, w, h);
    CALL1(frame, F_FORMAT, &format);
    SetLastError(MARK);
}

static HRESULT write_lines(DWORD lines, DWORD stride, DWORD size) {
    return CALL4(frame, F_PIXELS, lines, stride, size, pixels);
}

static void start(const char *name) {
    put(name);
    put("\r\n");
}

static void *palette_of(DWORD count, DWORD first) {
    static DWORD colors[32];
    void *palette = NULL;
    DWORD i;
    for (i = 0; i < 32; i++) {
        colors[i] = 0xff000000u + i * 0x010203u;
    }
    colors[0] = first;
    colors[1] = 0x80112233u;
    CALL1(wic, NEW_PALETTE, &palette);
    if (count != 0) {
        CALL2(palette, PALETTE_CUSTOM, colors, count);
    }
    SetLastError(MARK);
    return palette;
}

static void first_use(void) {
    DWORD i;
    GUID container, format = format_of_code(0x0c);
    start("first");
    for (i = 0; i < 2; i++) {
        stream = encoder = frame = bag = NULL;
        clear();
        CALL1(wic, NEW_STREAM, &stream);
        CALL2(stream, STREAM_FROM_MEMORY, target, sizeof target);
        SetLastError(MARK);
        called(" create", CALL3(wic, ENCODER, &JPEG, NULL, &encoder));
        called(" initialize", CALL2(encoder, ENC_INITIALIZE, stream, 2));
        called(" container", CALL1(encoder, ENC_CONTAINER, &container));
        bytes(" is", &container, 16);
        called(" frame", CALL2(encoder, ENC_FRAME, &frame, &bag));
        line(" frame-out", placed(frame));
        line(" bag-out", placed(bag));
        called(" frame-initialize", CALL1(frame, F_INITIALIZE, bag));
        called(" size", CALL2(frame, F_SIZE, 3, 2));
        called(" format", CALL1(frame, F_FORMAT, &format));
        called(" resolution", CALL4(frame, F_RESOLUTION, 0, 0x40580000, 0, 0x40520000));
        called(" pixels", write_lines(2, 12, 24));
        finish();
    }
}

static void negotiated(const GUID *given) {
    GUID format = *given;
    HRESULT hr;
    opened();
    CALL1(frame, F_INITIALIZE, bag);
    hr = CALL1(frame, F_FORMAT, &format);
    put(" ");
    put_hex((DWORD)hr);
    put(" ");
    put_format(&format);
    put(" ");
    put_byte(format.data4[7]);
    put("\r\n");
    closed();
}

static void formats_chosen(void) {
    DWORD i;
    start("formats");
    for (i = 0; i <= 0x43; i++) {
        GUID g = format_of_code(i);
        negotiated(&g);
    }
    for (i = 0; i < sizeof OTHERS / sizeof *OTHERS; i++) {
        negotiated(&OTHERS[i]);
    }
    negotiated(&NOTHING);
}

static void kinds(void) {
    static const DWORD codes[] = {0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x0b, 0x0c, 0x0d, 0x0e, 0x0f, 0x10, 0x15, 0x16};
    static const GUID bgra_fixed = {0x356de33c, 0x54d2, 0x4a23, {0xbb, 0x04, 0x9b, 0x7b, 0xf9, 0xb1, 0xd4, 0x2d}};
    DWORD i;
    start("kinds");
    for (i = 0; i < sizeof codes / sizeof *codes; i++) {
        void *palette = palette_of(2, 0xff445566u);
        line("kind", codes[i]);
        opened();
        ready(codes[i], 3, 2);
        called(" palette", CALL1(frame, F_PALETTE, palette));
        called(" pixels", write_lines(2, 32, 64));
        finish();
        RELEASE(palette);
    }
    {
        GUID g = bgra_fixed;
        start("bgra-fixed");
        opened();
        CALL1(frame, F_INITIALIZE, bag);
        CALL2(frame, F_SIZE, 3, 2);
        CALL1(frame, F_FORMAT, &g);
        SetLastError(MARK);
        called(" pixels", write_lines(2, 24, 48));
        finish();
    }
}

static void strides(void) {
    DWORD stride;
    start("strides");
    for (stride = 9; stride <= 13; stride++) {
        line("stride", stride);
        opened();
        ready(0x0c, 3, 2);
        called(" pixels", write_lines(2, stride, stride + 9));
        finish();
    }
    for (stride = 2; stride <= 5; stride++) {
        void *palette = palette_of(2, 0xff000000u);
        line("narrow", stride);
        opened();
        ready(0x01, 9, 2);
        CALL1(frame, F_PALETTE, palette);
        SetLastError(MARK);
        called(" pixels", write_lines(2, stride, stride + 2));
        finish();
        RELEASE(palette);
    }
}

static void palettes(void) {
    static const struct {
        DWORD code, on_frame, on_encoder;
    } cases[] = {{0x04, 17, 0}, {0x03, 17, 0}, {0x01, 4, 0}, {0x04, 0, 4}, {0x04, 3, 5}, {0x0c, 4, 4}};
    DWORD i;
    start("palettes");
    for (i = 0; i < sizeof cases / sizeof *cases; i++) {
        void *a = palette_of(cases[i].on_frame, 0xff102030u), *b = palette_of(cases[i].on_encoder, 0xff405060u);
        line("case", i);
        opened();
        if (cases[i].on_encoder != 0) {
            called(" encoder-palette", CALL1(encoder, ENC_PALETTE, b));
        }
        ready(cases[i].code, 3, 2);
        if (cases[i].on_frame != 0) {
            called(" frame-palette", CALL1(frame, F_PALETTE, a));
        }
        called(" pixels", write_lines(2, 16, 32));
        finish();
        RELEASE(a);
        RELEASE(b);
    }
    {
        void *a = palette_of(2, 0xff102030u), *b = palette_of(2, 0xff405060u), *none = palette_of(0, 0);
        start("copied");
        opened();
        called(" before-initialize", CALL1(frame, F_PALETTE, a));
        called(" encoder-null", CALL1(encoder, ENC_PALETTE, NULL));
        CALL1(frame, F_INITIALIZE, bag);
        SetLastError(MARK);
        called(" null", CALL1(frame, F_PALETTE, NULL));
        called(" empty", CALL1(frame, F_PALETTE, none));
        called(" first", CALL1(frame, F_PALETTE, a));
        ready(0x04, 3, 2);
        called(" second", CALL1(frame, F_PALETTE, b));
        CALL2(b, PALETTE_CUSTOM, pixels, 5);
        SetLastError(MARK);
        called(" pixels", write_lines(1, 4, 4));
        called(" late", CALL1(frame, F_PALETTE, a));
        called(" pixels", write_lines(1, 4, 4));
        finish();
        RELEASE(a);
        RELEASE(b);
        RELEASE(none);
    }
}

static void resolutions(void) {
    static const double dpis[] = {84758.63032002954, 43844.97060569215, 86114.78519924716, 1.1920928955078125e-7, 1.19e-7, 1.2e-7, 1.19209289e-7, 0.0, 1e39, 96.0, -1e-30, 3.5e38};
    DWORD i;
    start("resolutions");
    for (i = 0; i < 12; i++) {
        const DWORD *x = (const DWORD *)&dpis[i], *y = (const DWORD *)&dpis[i];
        line("dpi", i);
        opened();
        ready(0x0c, 1, 1);
        called(" set", CALL4(frame, F_RESOLUTION, x[0], x[1], y[0], y[1]));
        called(" pixels", write_lines(1, 4, 4));
        finish();
    }
}

static void empty_states(void) {
    GUID format = format_of_code(0x0c);
    start("before-initialize");
    opened();
    called(" size", CALL2(frame, F_SIZE, 3, 2));
    called(" resolution", CALL4(frame, F_RESOLUTION, 0, 0x40580000, 0, 0x40580000));
    called(" format", CALL1(frame, F_FORMAT, &format));
    called(" pixels", write_lines(2, 16, 32));
    called(" contexts", CALL2(frame, F_CONTEXTS, 0, NULL));
    called(" thumbnail", CALL1(frame, F_THUMBNAIL, NULL));
    called(" metadata", CALL1(frame, F_METADATA, NULL));
    finish();
    start("initialized-only");
    opened();
    called(" initialize-null", CALL1(frame, F_INITIALIZE, NULL));
    called(" initialize-again", CALL1(frame, F_INITIALIZE, bag));
    finish();
    start("no-size");
    opened();
    CALL1(frame, F_INITIALIZE, bag);
    SetLastError(MARK);
    called(" format", CALL1(frame, F_FORMAT, &format));
    called(" pixels", write_lines(2, 16, 32));
    finish();
    start("no-format");
    opened();
    CALL1(frame, F_INITIALIZE, bag);
    SetLastError(MARK);
    called(" size-no-width", CALL2(frame, F_SIZE, 0, 2));
    called(" size-no-height", CALL2(frame, F_SIZE, 3, 0));
    called(" size", CALL2(frame, F_SIZE, 3, 2));
    called(" size-again", CALL2(frame, F_SIZE, 3, 3));
    called(" pixels", write_lines(2, 16, 32));
    called(" format-null", CALL1(frame, F_FORMAT, NULL));
    called(" contexts", CALL2(frame, F_CONTEXTS, 0, NULL));
    called(" thumbnail", CALL1(frame, F_THUMBNAIL, NULL));
    finish();
    start("nothing");
    opened();
    finish();
}

static void writing(void) {
    GUID format;
    start("line-by-line");
    opened();
    ready(0x0c, 3, 3);
    called(" pixels", write_lines(1, 16, 16));
    called(" size-late", CALL2(frame, F_SIZE, 3, 4));
    format = format_of_code(0x0f);
    called(" format-late", CALL1(frame, F_FORMAT, &format));
    bytes(" given", &format, 16);
    called(" pixels", write_lines(1, 16, 16));
    called(" commit-early", CALL0(frame, F_COMMIT));
    called(" pixels", write_lines(1, 16, 16));
    called(" pixels-over", write_lines(1, 16, 16));
    finish();
    start("refused");
    opened();
    ready(0x0c, 3, 2);
    called(" stride-short", write_lines(2, 8, 32));
    called(" size-short", write_lines(2, 9, 17));
    called(" too-many", write_lines(3, 16, 48));
    called(" stride-and-lines", write_lines(3, 8, 64));
    called(" size-and-lines", write_lines(3, 9, 4));
    called(" stride-and-size", write_lines(2, 8, 4));
    called(" zero", write_lines(0, 16, 48));
    called(" zero-and-stride", write_lines(0, 8, 4));
    called(" null", CALL4(frame, F_PIXELS, 2, 16, 32, NULL));
    called(" null-lines", CALL4(frame, F_PIXELS, 3, 9, 27, NULL));
    called(" stride-huge", write_lines(2, 0x80000000u, 64));
    called(" pixels", write_lines(1, 16, 16));
    finish();
    start("huge");
    opened();
    ready(0x0c, 0x10000000, 0x10000000);
    called(" pixels", write_lines(1, 12, 12));
    called(" pixels-wide", write_lines(1, 0x30000000, 0x30000000));
    finish();
}

static void after(const char *name, DWORD step) {
    GUID format = format_of_code(0x0f);
    void *second = FILL, *other = FILL;
    start(name);
    opened();
    ready(0x0c, 3, 2);
    write_lines(2, 12, 24);
    if (step >= 1) {
        CALL0(frame, F_COMMIT);
    }
    if (step >= 2) {
        CALL0(encoder, ENC_COMMIT);
    }
    SetLastError(MARK);
    called(" size", CALL2(frame, F_SIZE, 3, 2));
    called(" resolution", CALL4(frame, F_RESOLUTION, 0, 0x40580000, 0, 0x40580000));
    called(" format", CALL1(frame, F_FORMAT, &format));
    called(" pixels", write_lines(1, 12, 12));
    called(" null-pixels", CALL4(frame, F_PIXELS, 1, 12, 12, NULL));
    called(" frame-initialize", CALL1(frame, F_INITIALIZE, NULL));
    called(" new-frame", CALL2(encoder, ENC_FRAME, &second, &other));
    line("  frame-out", placed(second));
    line("  bag-out", placed(other));
    called(" initialize", CALL2(encoder, ENC_INITIALIZE, stream, 2));
    called(" initialize-null", CALL2(encoder, ENC_INITIALIZE, NULL, 2));
    called(" framecommit", CALL0(frame, F_COMMIT));
    called(" commit", CALL0(encoder, ENC_COMMIT));
    file();
    closed();
}

static void encoders(void) {
    GUID container, format = format_of_code(0x0c);
    void *got = FILL, *second = FILL, *other = FILL, *palette = palette_of(2, 0xff000000u);
    start("methods");
    opened();
    called(" contexts", CALL2(encoder, ENC_CONTEXTS, 0, NULL));
    called(" palette-null", CALL1(encoder, ENC_PALETTE, NULL));
    called(" palette", CALL1(encoder, ENC_PALETTE, palette));
    called(" thumbnail", CALL1(encoder, ENC_THUMBNAIL, NULL));
    called(" preview", CALL1(encoder, ENC_PREVIEW, NULL));
    called(" metadata", CALL1(encoder, ENC_METADATA, &got));
    line("  out", placed(got));
    got = FILL;
    called(" frame-metadata", CALL1(frame, F_METADATA, &got));
    line("  out", placed(got));
    CALL1(frame, F_INITIALIZE, bag);
    SetLastError(MARK);
    finish();
    start("no-frame");
    stream = encoder = frame = bag = NULL;
    clear();
    CALL1(wic, NEW_STREAM, &stream);
    CALL2(stream, STREAM_FROM_MEMORY, target, sizeof target);
    CALL3(wic, ENCODER, &JPEG, NULL, &encoder);
    SetLastError(MARK);
    called(" new-frame", CALL2(encoder, ENC_FRAME, &second, &other));
    line("  frame-out", placed(second));
    line("  bag-out", placed(other));
    called(" commit", CALL0(encoder, ENC_COMMIT));
    called(" container", CALL1(encoder, ENC_CONTAINER, &container));
    called(" initialize-null", CALL2(encoder, ENC_INITIALIZE, NULL, 2));
    called(" initialize-memory-cache", CALL2(encoder, ENC_INITIALIZE, stream, 0));
    called(" initialize-file-cache", CALL2(encoder, ENC_INITIALIZE, stream, 1));
    called(" initialize-unknown-cache", CALL2(encoder, ENC_INITIALIZE, stream, 3));
    called(" initialize-after-refusal", CALL2(encoder, ENC_INITIALIZE, stream, 2));
    called(" new-frame-after-refusal", CALL2(encoder, ENC_FRAME, &second, &other));
    RELEASE(encoder);
    CALL3(wic, ENCODER, &JPEG, NULL, &encoder);
    SetLastError(MARK);
    called(" initialize-unknown-first", CALL2(encoder, ENC_INITIALIZE, stream, 3));
    called(" initialize-after-refusal", CALL2(encoder, ENC_INITIALIZE, stream, 2));
    RELEASE(encoder);
    CALL3(wic, ENCODER, &JPEG, NULL, &encoder);
    SetLastError(MARK);
    called(" initialize", CALL2(encoder, ENC_INITIALIZE, stream, 2));
    called(" commit", CALL0(encoder, ENC_COMMIT));
    called(" commit", CALL0(encoder, ENC_COMMIT));
    called(" new-frame-null", CALL2(encoder, ENC_FRAME, NULL, &other));
    line("  bag-out", placed(other));
    called(" new-frame", CALL2(encoder, ENC_FRAME, &frame, NULL));
    called(" frame-initialize", CALL1(frame, F_INITIALIZE, NULL));
    CALL2(frame, F_SIZE, 1, 1);
    CALL1(frame, F_FORMAT, &format);
    SetLastError(MARK);
    called(" pixels", write_lines(1, 3, 3));
    finish();
    start("raw-stream");
    stream = encoder = frame = bag = NULL;
    clear();
    CALL1(wic, NEW_STREAM, &stream);
    CALL3(wic, ENCODER, &JPEG, NULL, &encoder);
    SetLastError(MARK);
    called(" initialize", CALL2(encoder, ENC_INITIALIZE, stream, 2));
    called(" new-frame", CALL2(encoder, ENC_FRAME, &frame, &bag));
    closed();
    RELEASE(palette);
}

static void streams(void) {
    static const DWORD rooms[] = {0, 10, 54, 60, 66, 70};
    DWORD i;
    start("lead");
    stream = encoder = frame = bag = NULL;
    clear();
    CALL1(wic, NEW_STREAM, &stream);
    CALL2(stream, STREAM_FROM_MEMORY, target, sizeof target);
    CALL3(stream, STREAM_WRITE, "lead!", 5, 0);
    CALL3(wic, ENCODER, &JPEG, NULL, &encoder);
    CALL2(encoder, ENC_INITIALIZE, stream, 2);
    CALL2(encoder, ENC_FRAME, &frame, &bag);
    ready(0x0c, 3, 2);
    called(" pixels", write_lines(1, 12, 12));
    called(" pixels", write_lines(1, 12, 12));
    finish();
    start("moved");
    opened();
    ready(0x0c, 3, 2);
    CALL4(stream, STREAM_SEEK, 100, 0, 0, 0);
    SetLastError(MARK);
    called(" pixels", write_lines(1, 12, 12));
    CALL4(stream, STREAM_SEEK, 200, 0, 0, 0);
    SetLastError(MARK);
    called(" pixels", write_lines(1, 12, 12));
    CALL4(stream, STREAM_SEEK, 300, 0, 0, 0);
    SetLastError(MARK);
    called(" framecommit", CALL0(frame, F_COMMIT));
    called(" commit", CALL0(encoder, ENC_COMMIT));
    bytes(" file", target, 200);
    closed();
    for (i = 0; i < sizeof rooms / sizeof *rooms; i++) {
        line("room", rooms[i]);
        stream = encoder = frame = bag = NULL;
        clear();
        CALL1(wic, NEW_STREAM, &stream);
        CALL2(stream, STREAM_FROM_MEMORY, target, rooms[i]);
        CALL3(wic, ENCODER, &JPEG, NULL, &encoder);
        SetLastError(MARK);
        called(" initialize", CALL2(encoder, ENC_INITIALIZE, stream, 2));
        called(" new-frame", CALL2(encoder, ENC_FRAME, &frame, &bag));
        ready(0x0c, 3, 2);
        called(" pixels", write_lines(1, 12, 12));
        called(" pixels", write_lines(1, 12, 12));
        finish();
    }
    start("released");
    opened();
    ready(0x0c, 3, 2);
    line(" stream-release", RELEASE(stream));
    stream = NULL;
    called(" pixels", write_lines(2, 12, 24));
    called(" framecommit", CALL0(frame, F_COMMIT));
    called(" commit", CALL0(encoder, ENC_COMMIT));
    bytes(" file", target, 78);
    closed();
    start("global");
    {
        void *global = NULL;
        DWORD stat[18], done = FILLED, i2;
        static unsigned char back[128];
        CreateStreamOnHGlobal(NULL, 1, &global);
        stream = global;
        encoder = frame = bag = NULL;
        CALL3(wic, ENCODER, &JPEG, NULL, &encoder);
        SetLastError(MARK);
        called(" initialize", CALL2(encoder, ENC_INITIALIZE, stream, 2));
        called(" new-frame", CALL2(encoder, ENC_FRAME, &frame, &bag));
        ready(0x0c, 3, 2);
        called(" pixels", write_lines(1, 12, 12));
        called(" pixels", write_lines(1, 12, 12));
        called(" framecommit", CALL0(frame, F_COMMIT));
        called(" commit", CALL0(encoder, ENC_COMMIT));
        CALL2(global, STREAM_STAT, stat, 1);
        line(" size", stat[2]);
        CALL4(global, STREAM_SEEK, 0, 0, 0, 0);
        CALL3(global, STREAM_READ, back, sizeof back, &done);
        i2 = done < sizeof back ? done : 0;
        bytes(" file", back, i2);
        closed();
    }
}

static void count(const char *label, void *object) {
    put(label);
    line("", object != NULL ? references(object) : 0);
}

static void counts(const char *name) {
    start(name);
    count(" stream", stream);
    count(" encoder", encoder);
    count(" frame", frame);
    count(" bag", bag);
}

static void asked(const char *label, void *object, const GUID *iid) {
    void *got = FILL;
    SetLastError(MARK);
    called(label, QUERY(object, iid, &got));
    line("  out", placed(got));
    if (got != NULL && got != FILL) {
        line("  same", got == object);
        RELEASE(got);
    }
}

static void objects(void) {
    stream = encoder = frame = bag = NULL;
    clear();
    CALL1(wic, NEW_STREAM, &stream);
    CALL2(stream, STREAM_FROM_MEMORY, target, sizeof target);
    CALL3(wic, ENCODER, &JPEG, NULL, &encoder);
    counts("created");
    CALL2(encoder, ENC_INITIALIZE, stream, 2);
    counts("initialized");
    CALL2(encoder, ENC_FRAME, &frame, &bag);
    counts("framed");
    ready(0x0c, 3, 2);
    write_lines(2, 12, 24);
    CALL0(frame, F_COMMIT);
    CALL0(encoder, ENC_COMMIT);
    counts("committed");
    asked(" encoder-unknown", encoder, &IID_UNKNOWN);
    asked(" encoder-encoder", encoder, &IID_ENCODER);
    asked(" encoder-frame", encoder, &IID_ENCODE);
    asked(" frame-unknown", frame, &IID_UNKNOWN);
    asked(" frame-frame", frame, &IID_ENCODE);
    asked(" frame-source", frame, &IID_SOURCE);
    asked(" frame-encoder", frame, &IID_ENCODER);
    asked(" bag-unknown", bag, &IID_UNKNOWN);
    asked(" bag-bag", bag, &IID_BAG);
    line("release-encoder", RELEASE(encoder));
    encoder = NULL;
    counts("without-encoder");
    line("release-frame", RELEASE(frame));
    frame = NULL;
    counts("without-frame");
    closed();
}

static void created(const char *label, const GUID *container, const GUID *vendor) {
    void *made = FILL;
    SetLastError(MARK);
    called(label, CALL3(wic, ENCODER, container, vendor, &made));
    line("  out", placed(made));
    if (made != NULL && made != FILL) {
        RELEASE(made);
    }
}

static void creations(void) {
    start("creations");
    stream = NULL;
    created(" vendor", &JPEG, &MICROSOFT);
    created(" other-vendor", &JPEG, &NOTHING);
    created(" unknown-container", &NOTHING, NULL);
    created(" null-container", NULL, NULL);
    called(" null-out", CALL3(wic, ENCODER, &JPEG, NULL, NULL));
}




static void sizes(void) {
    static const DWORD sides[][2] = {{0x100000, 1}, {0x1000000, 1}, {0x2000000, 1}, {0x7ffffff, 1}, {0x8000000, 1}, {1, 0x1000000}, {1, 0x7fffffff}, {100000, 100000}, {0x8000, 0x8000}, {0xffff, 0xffff}, {65500, 1}, {65501, 1}, {1, 65501}, {40000, 40000}, {0x5000, 0x10000}, {0x7fffff, 1}};
    DWORD i;
    GUID format;
    start("sizes");
    for (i = 0; i < 16; i++) {
        line("case", i);
        opened();
        CALL1(frame, F_INITIALIZE, bag);
        SetLastError(MARK);
        called(" size", CALL2(frame, F_SIZE, sides[i][0], sides[i][1]));
        format = format_of_code(0x0c);
        called(" format", CALL1(frame, F_FORMAT, &format));
        format = format_of_code(0x05);
        called(" format1", CALL1(frame, F_FORMAT, &format));
        called(" size-again", CALL2(frame, F_SIZE, sides[i][0], sides[i][1]));
        closed();
    }
}

static void other_palettes(void) {
    static const DWORD codes[] = {0x05, 0x06, 0x07, 0x08, 0x0b, 0x0f, 0x15, 0x16};
    DWORD i;
    start("other-palettes");
    for (i = 0; i < 8; i++) {
        void *palette = palette_of(4, 0x00102030u);
        line("code", codes[i]);
        opened();
        ready(codes[i], 3, 2);
        called(" palette", CALL1(frame, F_PALETTE, palette));
        called(" pixels", write_lines(2, 32, 64));
        finish();
        RELEASE(palette);
    }
}



void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    for (i = 0; i < sizeof pixels; i++) {
        pixels[i] = (unsigned char)(i * 37 + 11);
    }
    sizes();
    other_palettes();
    first_use();
    formats_chosen();
    kinds();
    strides();
    palettes();
    resolutions();
    empty_states();
    writing();
    after("after-pixels", 0);
    after("after-frame-commit", 1);
    after("after-commit", 2);
    encoders();
    streams();
    objects();
    creations();
    ExitProcess(42);
}
