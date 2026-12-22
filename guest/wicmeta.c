/*
 * IWICMetadataQueryReader の測定: 入れ物ごとの全体と絵の読み手が並べる名前と値 (入れ子も全て)、名前の書き方ごとの答え、読み手と名前の
 * 並び (IEnumString) の方法の答えを書く。ファイルは wicfiles.h。
 */
#include "wicfile.h"
#include "wicfiles.h"

typedef unsigned short WCHAR;
IMPORT void WINAPI CoTaskMemFree(void *block);

static const GUID IID_READER = {0x30989668, 0xe1c9, 0x4597, {0xb3, 0x95, 0x45, 0x8e, 0xed, 0xb8, 0x08, 0xdf}};
static const GUID IID_STRINGS = {0x00000101, 0x0000, 0x0000, {0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}};

#define READER_CONTAINER 3
#define READER_LOCATION 4
#define READER_GET 5
#define READER_ENUM 6
#define ENUM_NEXT 3
#define ENUM_SKIP 4
#define ENUM_RESET 5
#define ENUM_CLONE 6

static void put_wide(const WCHAR *text) {
    char one[2] = {0, 0};
    for (; *text != 0; text++) {
        if (*text >= 0x20 && *text < 0x7f) {
            one[0] = (char)*text;
            put(one);
        } else {
            put("<");
            put_hex(*text);
            put(">");
        }
    }
}

static void widen(WCHAR *to, const char *from) {
    DWORD i;
    for (i = 0; from[i] != 0; i++) {
        to[i] = (WCHAR)(unsigned char)from[i];
    }
    to[i] = 0;
}

static void put_bytes(const unsigned char *data, DWORD count) {
    DWORD i;
    for (i = 0; i < count && i < 80; i++) {
        put_byte(data[i]);
    }
}

static void pad(DWORD depth) {
    DWORD i;
    for (i = 0; i <= depth; i++) {
        put("  ");
    }
}

static void walk(void *reader, DWORD depth);

/* PROPVARIANT (16 バイト: 種類・予約 3 語・値 8 バイト)。 */
static void value(const DWORD *variant, DWORD depth) {
    DWORD kind = variant[0] & 0xffffu;
    put(" vt=");
    put_hex(kind);
    put(" ");
    if (kind == 13) {
        void *object = (void *)variant[2], *reader = NULL;
        HRESULT hr = object == NULL ? -1 : QUERY(object, &IID_READER, &reader);
        put("reader=");
        put_hex((DWORD)hr);
        put("\r\n");
        if (hr == 0) {
            walk(reader, depth + 1);
            RELEASE(reader);
        }
        return;
    }
    if (kind == 30) {
        const char *text = (const char *)variant[2];
        put_bytes((const unsigned char *)text, length(text));
    } else if (kind == 31) {
        put_wide((const WCHAR *)variant[2]);
    } else if (kind == 65) {
        put_hex(variant[2]);
        put(" ");
        put_bytes((const unsigned char *)variant[3], variant[2]);
    } else if (kind == 0x1011 || kind == 0x1012 || kind == 0x1013) {
        put_hex(variant[2]);
        put(" ");
        put_bytes((const unsigned char *)variant[3], variant[2] << (kind - 0x1011));
    } else if (kind != 0) {
        put_hex(variant[3]);
        put(":");
        put_hex(variant[2]);
    }
    put("\r\n");
}

static HRESULT ask_name(void *reader, const WCHAR *name, DWORD depth) {
    DWORD variant[4] = {0, 0, 0, 0};
    HRESULT hr = CALL2(reader, READER_GET, name, variant);
    DWORD error = GetLastError();
    pad(depth);
    put_wide(name);
    put("=");
    put_hex((DWORD)hr);
    if (error != MARK) {
        put(" error=");
        put_hex(error);
    }
    if (hr == 0) {
        value(variant, depth);
    } else {
        put("\r\n");
    }
    SetLastError(MARK);
    return hr;
}

static void container_of(void *reader, DWORD depth) {
    GUID guid;
    WCHAR place[64];
    DWORD count = FILLED;
    HRESULT hr;
    fill(&guid, 0xcc, 16);
    fill(place, 0xcc, sizeof place);
    hr = CALL1(reader, READER_CONTAINER, &guid);
    pad(depth);
    put("container=");
    put_hex((DWORD)hr);
    put(" ");
    put_bytes((const unsigned char *)&guid, 16);
    hr = CALL3(reader, READER_LOCATION, 64, place, &count);
    put(" location=");
    put_hex((DWORD)hr);
    put(" ");
    put_hex(count);
    put(" ");
    put_wide(place);
    put("\r\n");
    SetLastError(MARK);
}

static void walk(void *reader, DWORD depth) {
    void *names = NULL;
    HRESULT hr;
    container_of(reader, depth);
    hr = CALL1(reader, READER_ENUM, &names);
    pad(depth);
    show("names", hr);
    if (hr != 0) {
        return;
    }
    for (;;) {
        WCHAR *name = NULL;
        DWORD got = 0;
        if (CALL3(names, ENUM_NEXT, 1, &name, &got) != 0 || got != 1) {
            break;
        }
        ask_name(reader, name, depth);
        CoTaskMemFree(name);
    }
    RELEASE(names);
    SetLastError(MARK);
}

static void methods(void *reader) {
    static const char *const asked[] = {"", "/", "//", "tEXt", "/text", "/tEXt", "/[0]tEXt", "/[1]tEXt", "/[2]tEXt", "/[9]tEXt", "/[*]tEXt",
        "/tEXt/", "/tEXt/{str=Software}", "/tEXt/{str=software}", "/TEXT/{str=Software}", "/tEXt/{STR=Software}", "/{str=Software}", "/tEXt/Software",
        "/tEXt/{str=Title}", "/[1]tEXt/{str=Title}", "/[0]tEXt/{str=Title}", "/tEXt/{str=None}", "/tEXt/{str=After}", "/tEXt/[0]{str=Software}", "/tEXt/[1]{str=Software}",
        "/sRGB/RenderingIntent", "/srgb/renderingintent", "/sRGB/{ushort=0}", "/sRGB/None", "/gAMA/ImageGamma", "/chunk", "/chunk/ImageGamma", "/pHYs", "/IHDR", "/PLTE", "/IDAT",
        "/grctlext/Delay", "/grctlext", "/logscrdesc/Width", "/imgdesc/Left", "/{ushort=0}", "/{}", "/{str=", "/app0/{ushort=0}", "/app0/{ushort=1}", "/com/TextEntry",
        "/ifd/{ushort=274}", "/app1/ifd/{ushort=274}", "System.Image.ColorSpace", "System.Photo.Orientation", "/xmp", "/iTXt", "/zTXt/{str=Comment}", "/{char=1}", "/{wstr=a}/{uint=1}"};
    WCHAR name[64], place[8];
    void *names = FILL, *clone = FILL, *got = FILL;
    WCHAR *many[4] = {FILL, FILL, FILL, FILL};
    DWORD i, count = FILLED;
    HRESULT hr;
    line("  references", references(reader));
    show("  unknown", QUERY(reader, &IID_UNKNOWN, &got));
    line("    same", got == reader);
    RELEASE(got);
    show("  source", QUERY(reader, &IID_SOURCE, &got));
    for (i = 0; i < sizeof asked / sizeof *asked; i++) {
        widen(name, asked[i]);
        ask_name(reader, name, 1);
        hr = CALL2(reader, READER_GET, name, NULL);
        put("      none=");
        put_hex((DWORD)hr);
        put("\r\n");
        SetLastError(MARK);
    }
    show("  location size", CALL3(reader, READER_LOCATION, 0, NULL, &count));
    line("    count", count);
    for (i = 0; i < 4; i++) {
        count = FILLED;
        fill(place, 0xcc, sizeof place);
        line("  room", i);
        show("  location", CALL3(reader, READER_LOCATION, i, place, &count));
        line("    count", count);
        bytes("    place", place, 8);
    }
    show("  location without count", CALL3(reader, READER_LOCATION, 8, place, NULL));
    show("  location nothing", CALL3(reader, READER_LOCATION, 0, NULL, NULL));
    show("  container null", CALL1(reader, READER_CONTAINER, NULL));
    show("  names null", CALL1(reader, READER_ENUM, NULL));
    show("  get null", CALL2(reader, READER_GET, NULL, NULL));
    show("  names", CALL1(reader, READER_ENUM, &names));
    line("    references", references(names));
    line("    reader references", references(reader));
    got = FILL;
    show("    strings", QUERY(names, &IID_STRINGS, &got));
    line("      same", got == names);
    RELEASE(got);
    count = FILLED;
    hr = show("    next 0", CALL3(names, ENUM_NEXT, 0, many, &count));
    line("      count", count);
    show("    next 2 without count", CALL3(names, ENUM_NEXT, 2, many, NULL));
    show("    next without room", CALL3(names, ENUM_NEXT, 1, NULL, &count));
    line("      count", count);
    show("    skip 0", CALL1(names, ENUM_SKIP, 0));
    CALL0(names, ENUM_RESET);
    show("    clone", CALL1(names, ENUM_CLONE, &clone));
    line("      references", references(clone));
    for (i = 0; i < 3; i++) {
        DWORD j;
        void *from = i == 0 ? names : clone;
        fill(many, 0xcc, sizeof many);
        count = FILLED;
        hr = show("    next 4", CALL3(from, ENUM_NEXT, 4, many, &count));
        line("      count", count);
        for (j = 0; j < 4; j++) {
            if (j < count && count <= 4) {
                put("      ");
                put_wide(many[j]);
                put("\r\n");
                CoTaskMemFree(many[j]);
            } else {
                line("      out", placed(many[j]));
            }
        }
        SetLastError(MARK);
    }
    (void)hr;
    show("    reset", CALL0(names, ENUM_RESET));
    many[0] = NULL;
    count = 0;
    show("    next 1", CALL3(names, ENUM_NEXT, 1, many, &count));
    line("      count", count);
    CoTaskMemFree(many[0]);
    CALL0(names, ENUM_RESET);
    /* 並びの終わりを越える Skip は落ちる。 */
    if (count == 1) {
        show("    skip 1", CALL1(names, ENUM_SKIP, 1));
    }
    show("    clone null", CALL1(names, ENUM_CLONE, NULL));
    line("    release clone", RELEASE(clone));
    line("    release", RELEASE(names));
    SetLastError(MARK);
}

void entry(void) {
    DWORD i, n, at = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    for (i = 0; i < sizeof files / sizeof *files; i++) {
        void *decoder, *frame, *reader, *again;
        DWORD frames = 0;
        put("file ");
        put(files[i].name);
        put("\r\n");
        decoder = decoder_of(small + at, files[i].size);
        at += files[i].size;
        reader = FILL;
        if (show(" whole", CALL1(decoder, DECODER_METADATA, &reader)) == 0) {
            walk(reader, 1);
            methods(reader);
            RELEASE(reader);
        }
        CALL1(decoder, DECODER_COUNT, &frames);
        for (n = 0; n < frames; n++) {
            line(" number", n);
            CALL2(decoder, DECODER_FRAME, n, &frame);
            SetLastError(MARK);
            reader = FILL;
            if (show(" frame", CALL1(frame, FRAME_METADATA, &reader)) == 0) {
                again = NULL;
                walk(reader, 1);
                CALL1(frame, FRAME_METADATA, &again);
                line("  same", again == reader);
                RELEASE(again);
                SetLastError(MARK);
                if (n == 0) {
                    methods(reader);
                }
                line("  frame references", references(frame));
                RELEASE(frame);
                line("  release", RELEASE(reader));
            } else {
                RELEASE(frame);
            }
        }
        RELEASE(decoder);
        SetLastError(MARK);
    }
    /* 終わりを越える Skip (落ちるなら、ここで終わる)。 */
    {
        void *decoder = decoder_of(small + files[0].size + files[1].size, files[2].size), *reader = NULL, *names = NULL;
        CALL1(decoder, DECODER_METADATA, &reader);
        CALL1(reader, READER_ENUM, &names);
        SetLastError(MARK);
        show("skip 3", CALL1(names, ENUM_SKIP, 3));
        show("skip 1", CALL1(names, ENUM_SKIP, 1));
        show("skip 100", CALL1(names, ENUM_SKIP, 100));
    }
    RELEASE(wic);
    ExitProcess(42);
}
