/*
 * GdipCreateHBITMAPFromBitmap の測定: 絵を背景の色に重ねた DIB の形と画素を、色の並びごと・背景の不透明度ごとに書く。
 */
#include "gdiplus.h"
#include "gdipbmp.h"
#include "gdi.h"

IMPORT DWORD WINAPI GdipCreateHBITMAPFromBitmap(GPOBJ bitmap, HBITMAP *made, DWORD background);

static const DWORD BACK[6] = {0x00000000u, 0xffffffffu, 0xff336699u, 0x80ff8040u, 0x00c08040u, 0x01ffffffu};

static void made(const char *name, DWORD status, HBITMAP got) {
    say(name);
    say("=");
    say_status(status);
    say(got == (HBITMAP)UNSET ? " unset" : got == NULL ? " null" : " made");
}

/* DIB の形と全ての画素。 */
static void shape(HBITMAP bitmap, BOOL pixels) {
    BITMAP info;
    DWORD got;
    info.type = info.width = info.height = info.width_bytes = -1;
    info.planes = info.bits_pixel = 0xffff;
    info.bits = NULL;
    got = (DWORD)GetObjectA(bitmap, sizeof info, &info);
    say_words(&got, 1);
    say_words((const DWORD *)&info.type, 4);
    say(" ");
    say_dec(info.planes);
    say(" ");
    say_dec(info.bits_pixel);
    say(info.bits == NULL ? " none" : " bits");
    if (pixels && info.bits != NULL) {
        say_words(info.bits, (DWORD)(info.width * info.height));
    }
    end_line();
}

static void formats(void) {
    DWORD i, b, x;
    for (i = 0; i < FORMATS; i++) {
        PIXEL_BYTE given[64];
        GPOBJ image = NULL;
        for (x = 0; x < 64; x++) {
            given[x] = (PIXEL_BYTE)(x * 37u + 11u);
        }
        if (FORMAT[i] == 0x001c400eu || FORMAT[i] == 0x0034400du) {
            for (x = 1; x < 64; x += 2) {
                given[x] &= 0x1f;
            }
        }
        GdipCreateBitmapFromScan0(3, 2, 32, FORMAT[i], given, &image);
        for (b = 0; b < 3; b++) {
            HBITMAP bitmap = (HBITMAP)UNSET;
            DWORD status = GdipCreateHBITMAPFromBitmap(image, &bitmap, BACK[b]);
            say("bitmap");
            say_words(&FORMAT[i], 1);
            say_words(&BACK[b], 1);
            made("", status, bitmap);
            if (status == 0) {
                shape(bitmap, TRUE);
                DeleteObject(bitmap);
            } else {
                end_line();
            }
        }
        GdipDisposeImage(image);
    }
}

/* 不透明度と成分の全ての組を、背景ごとに。 */
static void blends(DWORD format) {
    static DWORD given[256];
    DWORD b, k, x;
    for (b = 0; b < 6; b++) {
        for (k = 0; k < 8; k++) {
            GPOBJ image = NULL;
            HBITMAP bitmap = NULL;
            BITMAP info;
            for (x = 0; x < 256; x++) {
                DWORD c = (x * 73u + k * 29u) & 0xffu, d = 255u - x;
                given[x] = (x << 24) | (c << 16) | (d << 8) | (k * 36u);
            }
            GdipCreateBitmapFromScan0(256, 1, 1024, format, (PIXEL_BYTE *)given, &image);
            SetLastError(MARK);
            say("blend");
            say_words(&BACK[b], 1);
            made("", GdipCreateHBITMAPFromBitmap(image, &bitmap, BACK[b]), bitmap);
            GetObjectA(bitmap, sizeof info, &info);
            say_words(info.bits, 256);
            end_line();
            DeleteObject(bitmap);
            GdipDisposeImage(image);
        }
    }
}

static void refusals(const char *when, GPOBJ image) {
    HBITMAP bitmap = (HBITMAP)UNSET;
    DWORD status = GdipCreateHBITMAPFromBitmap(NULL, &bitmap, 0);
    say(when);
    made(".null_image", status, bitmap);
    end_line();
    if (image != NULL) {
        BITMAPDATA data;
        say(when);
        refused(".null_out", GdipCreateHBITMAPFromBitmap(image, NULL, 0));
        GdipBitmapLockBits(image, NULL, 1, ARGB, &data);
        status = GdipCreateHBITMAPFromBitmap(image, &bitmap, 0);
        say(when);
        made(".locked", status, bitmap);
        end_line();
        GdipBitmapUnlockBits(image, &data);
    }
}

void entry(void) {
    DWORD token;
    GPOBJ image;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    SetLastError(MARK);
    refusals("stopped", NULL);
    token = gp_start();
    image = new_bitmap(4, 4, ARGB);
    refusals("started", image);
    GdipDisposeImage(image);
    formats();
    blends(ARGB);
    blends(PARGB);
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
