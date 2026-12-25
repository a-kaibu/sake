/* GdipGetImageDecoders と GdipGetImageEncoders の答え。ポインタは答えの先頭からの位置で出す (DLL の名前は値のまま)。
 * 正解は Windows の出力 (guest/gdipcodec.golden)。 */
#include "gdiplus.h"

typedef unsigned char PIXEL_BYTE;
typedef unsigned short U16;

typedef struct {
    DWORD clsid[4];
    DWORD format[4];
    const U16 *name, *dll, *description, *extensions, *mime;
    DWORD flags, version, sigcount, sigsize;
    const PIXEL_BYTE *pattern, *mask;
} CODEC;

IMPORT DWORD WINAPI GdipGetImageDecodersSize(DWORD *count, DWORD *size);
IMPORT DWORD WINAPI GdipGetImageDecoders(DWORD count, DWORD size, CODEC *codecs);
IMPORT DWORD WINAPI GdipGetImageEncodersSize(DWORD *count, DWORD *size);
IMPORT DWORD WINAPI GdipGetImageEncoders(DWORD count, DWORD size, CODEC *codecs);

static PIXEL_BYTE room[16384];

static void text(const U16 *s) {
    say(" \"");
    while (s != NULL && *s != 0) {
        char c[2];
        c[0] = (char)*s++;
        c[1] = 0;
        say(c);
    }
    say("\"");
}

static void bytes(const PIXEL_BYTE *p, DWORD n) {
    DWORD i;
    say(" ");
    for (i = 0; i < n; i++) {
        static const char hex[] = "0123456789abcdef";
        char c[3];
        c[0] = hex[p[i] >> 4];
        c[1] = hex[p[i] & 15];
        c[2] = 0;
        say(c);
    }
}

static void dump(const char *name, DWORD count, DWORD size) {
    CODEC *codec = (CODEC *)room;
    DWORD i, k;
    for (i = 0; i < count; i++) {
        say(name);
        say(" ");
        say_dec(i);
        for (k = 0; k < 4; k++) {
            say(" ");
            say_hex(codec[i].clsid[k]);
        }
        for (k = 0; k < 4; k++) {
            say(" ");
            say_hex(codec[i].format[k]);
        }
        text(codec[i].name);
        text(codec[i].dll);
        text(codec[i].description);
        text(codec[i].extensions);
        text(codec[i].mime);
        say(" ");
        say_hex(codec[i].flags);
        say(" ");
        say_dec(codec[i].version);
        say(" ");
        say_dec(codec[i].sigcount);
        say(" ");
        say_dec(codec[i].sigsize);
        bytes(codec[i].pattern, codec[i].sigcount * codec[i].sigsize);
        bytes(codec[i].mask, codec[i].sigcount * codec[i].sigsize);
        /* 文字列の位置は答えの先頭から。 */
        say(" at ");
        say_dec((DWORD)((const PIXEL_BYTE *)codec[i].name - room));
        say(" ");
        say_dec((DWORD)((const PIXEL_BYTE *)codec[i].description - room));
        say(" ");
        say_dec((DWORD)((const PIXEL_BYTE *)codec[i].extensions - room));
        say(" ");
        say_dec((DWORD)((const PIXEL_BYTE *)codec[i].mime - room));
        say(" ");
        say_dec((DWORD)codec[i].dll);
        say(" ");
        say_dec((DWORD)((const PIXEL_BYTE *)codec[i].pattern - room));
        say(" ");
        say_dec((DWORD)((const PIXEL_BYTE *)codec[i].mask - room));
        end_line();
    }
    say(name);
    say(" size ");
    say_dec(count);
    say(" ");
    say_dec(size);
    end_line();
}

/* 最後の覆いの後から答えの終わりまでの、書かれなかったバイトと 0 でないバイトの数。 */
static void rest(DWORD count, DWORD size) {
    const CODEC *codec = (const CODEC *)room;
    DWORD i = (DWORD)(codec[count - 1].mask - room) + codec[count - 1].sigcount * codec[count - 1].sigsize;
    DWORD kept = 0, set = 0;
    say("rest ");
    say_dec(i);
    for (; i < size; i++) {
        kept += room[i] == 0xcc;
        set += room[i] != 0;
    }
    say(" ");
    say_dec(kept);
    say(" ");
    say_dec(set);
    say(" after ");
    say_dec(room[size]);
    end_line();
}

static void status(const char *name, DWORD s) {
    say(name);
    say(" ");
    say_dec(s);
    end_line();
    gp_flush();
}

void entry(void) {
    DWORD count, size, i, token;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    status("size", GdipGetImageDecodersSize(&count, &size));
    for (i = 0; i < sizeof room; i++) {
        room[i] = 0xcc;
    }
    status("short", GdipGetImageDecoders(count, size - 1, (CODEC *)room));
    status("long", GdipGetImageDecoders(count, size + 1, (CODEC *)room));
    status("fewer", GdipGetImageDecoders(count - 1, size, (CODEC *)room));
    status("nullout", GdipGetImageDecoders(count, size, NULL));
    status("zero", GdipGetImageDecoders(0, 0, (CODEC *)room));
    status("get", GdipGetImageDecoders(count, size, (CODEC *)room));
    dump("dec", count, size);
    rest(count, size);
    for (i = 0; i < sizeof room; i++) {
        room[i] = 0xcc;
    }
    status("esize", GdipGetImageEncodersSize(&count, &size));
    status("eget", GdipGetImageEncoders(count, size, (CODEC *)room));
    dump("enc", count, size);
    rest(count, size);
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
