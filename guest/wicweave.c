/*
 * 大きさの変換が源の行を読む順の、外から見えるところの測定。
 * 一つの絵に大きさの変換を何個か載せて、絵の写しと混ぜて写し、流れの位置・最後のエラー・画素を書く (ファイルは wicfiles.h)。
 * 続けて、写しの間に源のビットマップを書き換え、前の写しから残る行が見えるところを書く。
 */
#include "wicfile.h"
#include "wicfiles.h"

IMPORT HRESULT WINAPI CreateStreamOnHGlobal(HANDLE block, BOOL release, void **stream);

static const GUID GRAY8 = WIC_FORMAT(0x08);
static unsigned char pixels[8192];
static DWORD seed = 7;

static DWORD below(DWORD top) {
    seed = seed * 1103515245u + 12345u;
    return (seed >> 16) % top;
}

/* source の矩形を写し、答え・最後のエラー・画素の FNV-1a を書く。 */
static void copied(void *source, const WICRECT *rect, DWORD bits) {
    DWORD row = ((DWORD)rect->w * bits + 7) / 8, hash = 2166136261u, i;
    HRESULT hr;
    fill(pixels, 0xcc, row * (DWORD)rect->h);
    SetLastError(MARK);
    hr = CALL4(source, COPY_PIXELS, rect, row, row * (DWORD)rect->h, pixels);
    put(" ");
    put_hex((DWORD)hr);
    put(" ");
    put_hex(GetLastError());
    for (i = 0; i < row * (DWORD)rect->h; i++) {
        hash = (hash ^ pixels[i]) * 16777619u;
    }
    put(" ");
    put_hex(hash);
}

static void some(WICRECT *rect, DWORD w, DWORD h) {
    rect->x = below(2) ? 0 : (int)below(w);
    rect->w = rect->x == 0 ? (int)w : 1 + (int)below(w - (DWORD)rect->x);
    rect->y = (int)below(h);
    rect->h = 1 + (int)(below(2) ? 0 : below(h - (DWORD)rect->y));
}

static DWORD bits_of(void *source) {
    GUID format;
    int i;
    CALL1(source, GET_FORMAT, &format);
    for (i = 0; i < FORMATS; i++) {
        if (same_guid(&format, &formats[i].guid)) {
            return formats[i].bits;
        }
    }
    return 0;
}

static void *scaled(void *source, DWORD w, DWORD h, DWORD mode) {
    void *made = NULL;
    CALL1(wic, NEW_SCALER, &made);
    CALL4(made, INITIALIZE, source, w, h, mode);
    return made;
}

/* 0 番は絵、ほかは大きさの変換。 */
static void files_of(void) {
    DWORD i, at = 0;
    for (i = 0; i < sizeof files / sizeof *files; i++) {
        void *stream = NULL, *decoder = NULL, *sources[8];
        DWORD w = 0, h = 0, k, sizes[8][2], bits[8];
        put(files[i].name);
        put("\r\n");
        CreateStreamOnHGlobal(NULL, 1, &stream);
        CALL3(stream, STREAM_WRITE, small + at, files[i].size, NULL);
        CALL4(stream, STREAM_SEEK, 0, 0, 0, NULL);
        at += files[i].size;
        CALL4(wic, DECODER_STREAM, stream, NULL, 0, &decoder);
        CALL2(decoder, DECODER_FRAME, 0, &sources[0]);
        CALL2(sources[0], GET_SIZE, &w, &h);
        for (k = 0; k < 8; k++) {
            sizes[k][0] = k == 5 ? (w + 1) / 2 : k == 6 ? (w + 3) / 4 : k == 7 ? 1 : w;
            sizes[k][1] = k == 5 ? (h + 1) / 2 : k == 6 ? (h + 3) / 4 : k == 7 ? 1 : h;
            if (k > 0) {
                sources[k] = scaled(sources[0], sizes[k][0], sizes[k][1], k < 5 ? k - 1 : k == 5 ? 0 : k == 6 ? 3 : 1);
            }
            bits[k] = bits_of(sources[k]);
        }
        for (k = 0; k < 60; k++) {
            DWORD pick = below(8), place[2] = {FILLED, FILLED};
            WICRECT rect;
            some(&rect, sizes[pick][0], sizes[pick][1]);
            CALL4(stream, STREAM_SEEK, 5, 0, 0, NULL);
            put(" ");
            put_hex(pick);
            put(" ");
            put_hex((DWORD)rect.y);
            put(",");
            put_hex((DWORD)rect.h);
            copied(sources[pick], &rect, bits[pick]);
            CALL4(stream, STREAM_SEEK, 0, 0, 1, place);
            put(" at=");
            put_hex(place[0]);
            put("\r\n");
        }
        for (k = 8; k > 0; k--) {
            RELEASE(sources[k - 1]);
        }
        RELEASE(decoder);
        RELEASE(stream);
    }
}

/* ビットマップの全ての画素を、新しい値にする。 */
static void repaint(void *bitmap, DWORD bytes_of) {
    void *lock = NULL;
    unsigned char *data = NULL;
    DWORD size = 0, i;
    CALL3(bitmap, LOCK, NULL, 2, &lock);
    CALL2(lock, LOCK_DATA, &size, &data);
    for (i = 0; i < bytes_of; i++) {
        data[i] = (unsigned char)below(256);
    }
    RELEASE(lock);
}

static void changes(void) {
    static const DWORD sizes[][2] = {{7, 11}, {4, 5}, {12, 25}, {5, 11}, {7, 6}};
    DWORD mode, i, k;
    for (mode = 0; mode < 5; mode++) {
        for (i = 0; i < sizeof sizes / sizeof *sizes; i++) {
            void *bitmap = NULL, *made;
            WICRECT rect = {0, 0, 0, 0};
            put("changed ");
            put_hex(mode);
            put(" ");
            put_hex(i);
            put("\r\n");
            CALL5(wic, NEW_BITMAP, 7, 11, &GRAY8, 1, &bitmap);
            repaint(bitmap, 88);
            made = scaled(bitmap, sizes[i][0], sizes[i][1], mode);
            for (k = 0; k < 24; k++) {
                if (k % 4 != 3) {
                    some(&rect, sizes[i][0], sizes[i][1]);
                }
                if (k % 3 == 2) {
                    /* 前の続き。 */
                    rect.y = rect.y + rect.h < (int)sizes[i][1] ? rect.y + rect.h : rect.y;
                    rect.h = 1;
                }
                put(" ");
                put_hex((DWORD)rect.y);
                copied(made, &rect, 8);
                put("\r\n");
                if (below(3)) {
                    repaint(bitmap, 88);
                }
            }
            RELEASE(made);
            RELEASE(bitmap);
        }
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    files_of();
    changes();
    RELEASE(wic);
    ExitProcess(42);
}
