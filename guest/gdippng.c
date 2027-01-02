/* GdipSaveImageToFile の PNG の符号化器が書くファイル。 */
#include "gdiplus.h"
#include "gdipbmp.h"
#include "gdi.h"

typedef unsigned short WCHAR;
typedef struct {
    DWORD a;
    WORD b, c;
    BYTE d[8];
} CLSID;

IMPORT DWORD WINAPI GdipSaveImageToFile(GPOBJ image, const WCHAR *file, const CLSID *encoder, const void *params);
IMPORT DWORD WINAPI GdipBitmapSetResolution(GPOBJ image, DWORD x, DWORD y);
IMPORT HANDLE WINAPI CreateFileA(const char *name, DWORD access, DWORD share, void *security, DWORD disposition, DWORD flags, HANDLE model);
IMPORT BOOL WINAPI ReadFile(HANDLE file, void *data, DWORD size, DWORD *read, void *overlapped);
IMPORT BOOL WINAPI WriteFile(HANDLE file, const void *data, DWORD size, DWORD *written, void *overlapped);
IMPORT DWORD WINAPI GdipLoadImageFromFile(const WCHAR *file, GPOBJ *image);
IMPORT DWORD WINAPI GdipBitmapSetPixel(GPOBJ image, int x, int y, DWORD color);
IMPORT BOOL WINAPI CloseHandle(HANDLE object);
IMPORT BOOL WINAPI DeleteFileA(const char *name);

static const CLSID PNG_ENCODER = {0x557cf406, 0x1a04, 0x11d3, {0x9a, 0x73, 0x00, 0x00, 0xf8, 0x1e, 0xf3, 0x2e}};
static const WCHAR WIDE[] = {'s', 'a', 'k', 'e', '_', 'p', 'n', 'g', '.', 'p', 'n', 'g', 0};
#define NARROW "sake_png.png"
static const CLSID BMP_ENCODER = {0x557cf400, 0x1a04, 0x11d3, {0x9a, 0x73, 0x00, 0x00, 0xf8, 0x1e, 0xf3, 0x2e}};
IMPORT long WINAPI CreateStreamOnHGlobal(void *memory, DWORD delete_on_release, void **stream);
IMPORT long WINAPI GetHGlobalFromStream(void *stream, void **memory);
IMPORT DWORD WINAPI GlobalSize(void *memory);
IMPORT void *WINAPI GlobalLock(void *memory);
IMPORT DWORD WINAPI GdipLoadImageFromFile(const WCHAR *file, GPOBJ *image);
IMPORT DWORD WINAPI GdipSaveImageToStream(GPOBJ image, void *stream, const CLSID *encoder, const void *params);

/* ファイル name の長さと中身の語を書く。無ければ nofile。 */
static void dump(const char *path) {
    static DWORD words[2500];
    DWORD got = 0, i;
    HANDLE file = CreateFileA(path, 0x80000000u, 1, NULL, 3, 0, NULL);
    for (i = 0; i < 2500; i++) {
        words[i] = 0;
    }
    if (file == (HANDLE)(DWORD)-1) {
        say("nofile");
        end_line();
        return;
    }
    ReadFile(file, words, sizeof words, &got, NULL);
    CloseHandle(file);
    say("file");
    say_dec(got);
    end_line();
    for (i = 0; i < (got + 3) / 4; i++) {
        say_words(&words[i], 1);
        if (i % 8 == 7) {
            end_line();
        }
    }
    end_line();
}

/* 状態と最後のエラーを書き、残るファイルを書いて消す。 */
static void save_as(const char *name, GPOBJ image, const WCHAR *path, const CLSID *encoder, const void *params) {
    say(name);
    end_line();
    SetLastError(MARK);
    say_status(GdipSaveImageToFile(image, path, encoder, params));
    end_line();
    dump(NARROW);
    DeleteFileA(NARROW);
}

static unsigned char data[40 * 40 * 8];

static void pattern(void) {
    int i;
    for (i = 0; i < (int)sizeof data; i++) {
        data[i] = (unsigned char)(i * 37 + 11);
    }
}

static GPOBJ make(int w, int h, DWORD format) {
    GPOBJ image = NULL;
    int stride = ((w * (int)((format >> 8) & 0xff) + 31) / 32) * 4;
    pattern();
    GdipCreateBitmapFromScan0(w, h, stride, format, data, &image);
    return image;
}

static void once(const char *name, GPOBJ image) {
    save_as(name, image, WIDE, &PNG_ENCODER, NULL);
    GdipDisposeImage(image);
}

void entry(void) {
    static const struct {
        const char *name;
        DWORD format;
    } KINDS[] = {{"argb", 0x26200a}, {"pargb", 0xe200b}, {"rgb32", 0x22009}, {"rgb24", 0x21808}, {"rgb555", 0x21005}, {"rgb565", 0x21006}, {"indexed1", 0x30101}, {"indexed4", 0x30402}, {"indexed8", 0x30803}, {"argb64", 0x34400d}, {"rgb48", 0x10300c}, {"argb1555", 0x61007}};
    DWORD token, i;
    GPOBJ image;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    for (i = 0; i < sizeof KINDS / sizeof KINDS[0]; i++) {
        once(KINDS[i].name, make(5, 3, KINDS[i].format));
    }
    image = make(3, 2, 0x26200a);
    GdipBitmapSetResolution(image, 0x43960000u, 0x43160000u);
    once("resolution", image);
    image = NULL;
    GdipCreateBitmapFromScan0(40, 30, 0, 0x26200a, NULL, &image);
    once("blank", image);
    {
        static const struct {
            const char *name;
            int w, h, stride;
            DWORD format, seed;
        } BIG[] = {{"big24", 50, 40, 152, 0x21808, 3}, {"big32", 40, 40, 160, 0x26200a, 5}, {"big8", 100, 60, 100, 0x30803, 7}, {"big24b", 61, 50, 184, 0x21808, 11}, {"big1", 200, 100, 28, 0x30101, 13}};
        int k;
        for (k = 0; k < 5; k++) {
            DWORD state = BIG[k].seed;
            int j, n = BIG[k].stride * BIG[k].h;
            GPOBJ big = NULL;
            for (j = 0; j < n; j++) {
                state = state * 1103515245 + 12345;
                data[j] = (unsigned char)(((state >> 16) & 3) == 0 ? (state >> 20) & 31 : (j / 11 + j / 53) & 31);
            }
            GdipCreateBitmapFromScan0(BIG[k].w, BIG[k].h, BIG[k].stride, BIG[k].format, data, &big);
            once(BIG[k].name, big);
        }
    }
    image = make(3, 2, 0x26200a);
    save_as("bmp_after_png", image, WIDE, &BMP_ENCODER, NULL);
    save_as("bmp_again", image, WIDE, &BMP_ENCODER, NULL);
    save_as("png_after_bmp", image, WIDE, &PNG_ENCODER, NULL);
    {
        void *stream = NULL, *memory = NULL;
        DWORD size, k;
        const DWORD *words;
        CreateStreamOnHGlobal(NULL, 1, &stream);
        SetLastError(MARK);
        say("stream ");
        say_status(GdipSaveImageToStream(image, stream, &PNG_ENCODER, NULL));
        GetHGlobalFromStream(stream, &memory);
        size = GlobalSize(memory);
        words = (const DWORD *)GlobalLock(memory);
        say(" ");
        say_dec(size);
        for (k = 0; k < (size + 3) / 4 && k < 64; k++) {
            say_words(&words[k], 1);
        }
        end_line();
    }
    GdipDisposeImage(image);
    {
        static const WCHAR BMPF[] = {'s', 'a', 'k', 'e', '_', 'p', '.', 'b', 'm', 'p', 0};
        GPOBJ from = NULL, loaded = NULL;
        int f;
        static const DWORD LOADS[3] = {0x21808, 0x26200a, 0x30803};
        for (f = 0; f < 3; f++) {
            from = make(3, 2, LOADS[f]);
            GdipBitmapSetResolution(from, 0x43960000u, 0x43160000u);
            GdipSaveImageToFile(from, BMPF, &BMP_ENCODER, NULL);
            GdipDisposeImage(from);
            loaded = NULL;
            GdipLoadImageFromFile(BMPF, &loaded);
            save_as("from_bmp", loaded, WIDE, &PNG_ENCODER, NULL);
            GdipDisposeImage(loaded);
        }
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
