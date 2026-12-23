/*
 * IWICMetadataQueryReader の、ASCII でない文字の名前と、番目の代わりの `[*]` の測定。名前の並び・尋ねた答え・最後のエラーと、流れの位置を
 * 書く。ファイルは wicwide.h。
 */
#include "wicmeta.h"
#include "wicstepfiles.h"
#include "wicwide.h"

static void *stream, *decoder, *frame;
static const char *const kinds[] = {"sRGB", "tEXt", "iTXt", "gAMA", "cHRM", "bKGD", "tIME", "hIST", "unknown", "app0", "com", "luminance", "chrominance", "logscrdesc", "appext", "commentext", "imgdesc", "grctlext"};
static const char *const tails[] = {"", "/", "/none", "/{ushort=0}", "/{ushort=1}", "/{str=Software}", "/xmp", "/[0]none"};

static void *opened_of(const unsigned char *bytes, DWORD size, int whole) {
    void *reader = NULL;
    CALL1(wic, NEW_STREAM, &stream);
    CALL2(stream, STREAM_FROM_MEMORY, bytes, size);
    CALL4(wic, DECODER_STREAM, stream, NULL, 0, &decoder);
    CALL2(decoder, DECODER_FRAME, 0, &frame);
    CALL1(whole ? decoder : frame, whole ? DECODER_METADATA : FRAME_METADATA, &reader);
    SetLastError(MARK);
    return reader;
}

static void *opened(void) {
    return opened_of(lettered, sizeof lettered, 0);
}

static void closed(void *reader) {
    RELEASE(reader);
    RELEASE(frame);
    RELEASE(decoder);
    RELEASE(stream);
}

static void *got(void *reader, const WCHAR *name) {
    DWORD variant[4] = {0, 0, 0, 0}, place[2] = {FILLED, FILLED}, error;
    HRESULT hr;
    SetLastError(MARK);
    hr = CALL2(reader, READER_GET, name, variant);
    error = GetLastError();
    put("  ");
    put_wide(name);
    put("=");
    put_hex((DWORD)hr);
    if (error != MARK) {
        put(" error=");
        put_hex(error);
    }
    CALL4(stream, STREAM_SEEK, 0, 0, 1, place);
    put(" at=");
    put_hex(place[0]);
    put(" vt=");
    put_hex(variant[0] & 0xffff);
    if ((variant[0] & 0xffff) == 30) {
        put(" ");
        put((const char *)variant[2]);
        CoTaskMemFree((void *)variant[2]);
    }
    put("\r\n");
    if ((variant[0] & 0xffff) == 13) {
        void *inner = NULL;
        QUERY((void *)variant[2], &IID_READER, &inner);
        RELEASE((void *)variant[2]);
        return inner;
    }
    return NULL;
}

/* 名前の前後に挟む真ん中の字。 */
static const WCHAR letters[] = {'e', '?', 0xe9, 0xe8, 0x113, 0x20ac, 0x80, 0x81, 0x65e5, 0xff45, 0xc9};
static const char *const heads[] = {"/{str=K", "/{wstr=K", "/K"};

static const char *const stars[] = {"/[*]tEXt", "/[*]sRGB", "/[*]none", "/[*]", "/[*]/", "/[*]iTXt", "/[*]app0", "/[*]tEXt/", "/[*]tEXt/{str=Key}", "/[*]sRGB/RenderingIntent", "/tEXt[*]", "/tEXt/[*]{str=Key}", "/tEXt/[*]Key", "/sRGB/[*]RenderingIntent",
    "/sRGB/[*]", "/sRGB/[*]none", "/sRGB/[*]tEXt", "/[*][0]tEXt", "/[0][*]tEXt", "/[**]tEXt", "/[*0]tEXt", "/[0*]tEXt", "/[*", "/[*tEXt", "/[ *]tEXt", "/[* ]tEXt", "/[]tEXt", "/[\\*]tEXt", "/[*]\\tEXt", "/[*]tEXt x", "/[*]{str=tEXt}", "/[*]{wstr=tEXt}",
    "/[*]{guid=568d8936-c0a9-4923-905d-df2b38238fbc}", "/[*]{ushort=1}", "/[*]{}", "/[*]ifd", "/[*]tEXt/none/x", "/[1]sRGB/[*]x", "/[*]xmp"};

void entry(void) {
    DWORD i, k, n;
    void *reader, *inner;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    reader = opened();
    put("names\r\n");
    walk(reader, 1);
    for (n = 0; n < 5; n++) {
        WCHAR block[] = {'/', '[', (WCHAR)('0' + n), ']', 't', 'E', 'X', 't', 0};
        inner = got(reader, block);
        for (i = 0; i < sizeof letters / sizeof *letters; i++) {
            for (k = 0; k < sizeof heads / sizeof *heads; k++) {
                WCHAR name[32];
                DWORD at = 0;
                widen(name, heads[k]);
                while (name[at] != 0) {
                    at++;
                }
                name[at] = letters[i];
                name[at + 1] = 'y';
                name[at + 2] = k == 2 ? 0 : '}';
                name[at + 3] = 0;
                got(inner, name);
            }
        }
        RELEASE(inner);
    }
    closed(reader);
    for (i = 0; i < sizeof stars / sizeof *stars; i++) {
        WCHAR name[96];
        widen(name, stars[i]);
        reader = opened();
        for (k = 0; k < 2; k++) {
            inner = got(reader, name);
            if (inner != NULL) {
                RELEASE(inner);
            }
        }
        closed(reader);
    }
    reader = opened();
    {
        WCHAR name[96];
        widen(name, "/sRGB");
        inner = got(reader, name);
        for (i = 0; i < sizeof stars / sizeof *stars; i++) {
            void *deep;
            widen(name, stars[i]);
            deep = got(inner, name);
            if (deep != NULL) {
                RELEASE(deep);
            }
        }
        RELEASE(inner);
    }
    closed(reader);
    for (n = 0; n < 4; n++) {
        DWORD start = 0, whole = n == 3, number = whole ? 2 : n;
        for (i = 0; i < number; i++) {
            start += files[i].size;
        }
        put(files[number].name);
        put(whole ? " whole\r\n" : "\r\n");
        for (i = 0; i < sizeof kinds / sizeof *kinds; i++) {
            reader = opened_of(small + start, files[number].size, (int)whole);
            for (k = 0; k < sizeof tails / sizeof *tails; k++) {
                WCHAR name[96];
                DWORD at = 0;
                widen(name, "/[*]");
                widen(name + 4, kinds[i]);
                while (name[at] != 0) {
                    at++;
                }
                widen(name + at, tails[k]);
                inner = got(reader, name);
                if (inner != NULL) {
                    RELEASE(inner);
                }
            }
            closed(reader);
        }
    }
    RELEASE(wic);
    ExitProcess(42);
}
