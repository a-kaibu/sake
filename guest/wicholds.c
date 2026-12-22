/*
 * IWICMetadataQueryReader が、絵とデコーダーの参照の数をどう変えるかの測定: 読み手を取る・値を読む・入れ子の読み手を持つ・放すごとに、
 * 絵・デコーダー・読み手の参照の数を書く。親を先に放したときの読み手の答えも書く。ファイルは wicfiles.h。
 */
#include "wicmeta.h"
#include "wicfiles.h"

static void *decoder, *frame, *second;

static void counts(const char *what) {
    put("    ");
    put(what);
    put(" decoder=");
    put_hex(references(decoder));
    put(" frame=");
    put_hex(references(frame));
    if (second != NULL) {
        put(" second=");
        put_hex(references(second));
    }
    put("\r\n");
}

static void *step(void *reader, const char *text, void **inner) {
    DWORD variant[4] = {0, 0, 0, 0};
    WCHAR name[64];
    HRESULT hr;
    widen(name, text);
    hr = CALL2(reader, READER_GET, name, inner == NULL ? NULL : variant);
    put("   ");
    put(text);
    put("=");
    put_hex((DWORD)hr);
    put("\r\n");
    if (inner != NULL && hr == 0 && (variant[0] & 0xffff) == 13) {
        *inner = (void *)variant[2];
    }
    counts(text);
    return NULL;
}

void entry(void) {
    static const char *const names[] = {"/logscrdesc", "/imgdesc", "/grctlext", "/sRGB", "/gAMA", "/tEXt", "/[1]tEXt", "/iTXt", "/iTXt/xmp", "/iTXt/Keyword", "/tEXt/Software", "/app0", "/com", "/com/TextEntry", "/luminance"};
    DWORD i, k, at = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    for (i = 0; i < sizeof files / sizeof *files; i++) {
        void *reader = NULL, *again = NULL, *whole = NULL, *enumerator = NULL, *inner;
        put(files[i].name);
        put("\r\n");
        decoder = decoder_of(small + at, files[i].size);
        at += files[i].size;
        CALL2(decoder, DECODER_FRAME, 0, &frame);
        second = NULL;
        CALL2(decoder, DECODER_FRAME, 1, &second);
        counts("start");
        CALL1(decoder, DECODER_METADATA, &whole);
        counts("whole");
        if (whole != NULL) {
            RELEASE(whole);
            counts("whole released");
        }
        if (CALL1(frame, FRAME_METADATA, &reader) == 0) {
            counts("reader");
            CALL1(frame, FRAME_METADATA, &again);
            counts("again");
            line("    again released", RELEASE(again));
            counts("again released");
            CALL1(reader, READER_ENUM, &enumerator);
            counts("names");
            RELEASE(enumerator);
            counts("names released");
            for (k = 0; k < sizeof names / sizeof *names; k++) {
                step(reader, names[k], NULL);
                inner = NULL;
                step(reader, names[k], &inner);
                if (inner != NULL) {
                    line("    inner references", references(inner));
                    line("    reader references", references(reader));
                    line("    inner released", RELEASE(inner));
                    counts("inner released");
                }
            }
            if (second != NULL) {
                CALL1(second, FRAME_METADATA, &again);
                counts("second reader");
                RELEASE(again);
                counts("second released");
            }
            line("    reader released", RELEASE(reader));
            counts("reader released");
            CALL1(frame, FRAME_METADATA, &reader);
            counts("reader once more");
            /* 親を先に放す。 */
            line("    frame released", RELEASE(frame));
            if (second != NULL) {
                line("    second released", RELEASE(second));
            }
            line("    decoder references", references(decoder));
            line("    decoder released", RELEASE(decoder));
            walk(reader, 1);
            line("    reader released", RELEASE(reader));
        }
        SetLastError(MARK);
    }
    RELEASE(wic);
    ExitProcess(42);
}
