/* GdipSaveImageToFile の BMP の符号化器: 絵の色の並びと行の並びごとの書かれるファイル、失敗する呼び出しの状態と最後のエラー、残るファイルを書く。 */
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

static const CLSID BMP_ENCODER = {0x557cf400, 0x1a04, 0x11d3, {0x9a, 0x73, 0x00, 0x00, 0xf8, 0x1e, 0xf3, 0x2e}};
static const CLSID OTHER = {0x12345678, 0x1a04, 0x11d3, {0x9a, 0x73, 0x00, 0x00, 0xf8, 0x1e, 0xf3, 0x2e}};
static const WCHAR WIDE[] = {'s', 'a', 'k', 'e', '_', 's', 'a', 'v', '.', 'b', 'm', 'p', 0};
static const WCHAR MISSING[] = {'n', 'o', 'd', 'i', 'r', '\\', 'x', '.', 'b', 'm', 'p', 0};
static const WCHAR EMPTY[] = {0};
static const WCHAR SECOND[] = {'s', 'a', 'k', 'e', '_', 's', '2', '.', 'b', 'm', 'p', 0};
#define NARROW "sake_sav.bmp"

/* ファイル name の長さと中身の語を書く。無ければ nofile。 */
static void dump(const char *path) {
    static DWORD words[700];
    DWORD got = 0, i;
    HANDLE file = CreateFileA(path, 0x80000000u, 1, NULL, 3, 0, NULL);
    for (i = 0; i < 700; i++) {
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

static void save(const char *name, GPOBJ image) {
    save_as(name, image, WIDE, &BMP_ENCODER, NULL);
}

static void once(const char *name, GPOBJ image) {
    save(name, image);
    GdipDisposeImage(image);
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

static GPOBJ over(int w, int h, int stride, DWORD format) {
    GPOBJ image = NULL;
    pattern();
    GdipCreateBitmapFromScan0(w, h, stride, format, stride < 0 ? data + 2048 : data, &image);
    return image;
}

/* 150 バイトの中身のファイルを作る。 */
static void fill(void) {
    static DWORD junk[40];
    DWORD done;
    HANDLE file = CreateFileA(NARROW, 0x40000000u, 0, NULL, 2, 0, NULL);
    int i;
    for (i = 0; i < 40; i++) {
        junk[i] = 0x11111111u * (i % 16);
    }
    WriteFile(file, junk, 150, &done, NULL);
    CloseHandle(file);
}

void entry(void) {
    static const DWORD none[1] = {0};
    static const struct {
        const char *name;
        DWORD format;
    } KINDS[] = {{"argb", 0x26200a}, {"pargb", 0xe200b}, {"rgb32", 0x22009}, {"rgb24", 0x21808}, {"rgb555", 0x21005}, {"rgb565", 0x21006}, {"indexed1", 0x30101}, {"indexed4", 0x30402}, {"indexed8", 0x30803}, {"argb64", 0x34400d}, {"gray16", 0x101004}};
    DWORD token, i;
    GPOBJ image, loaded = NULL;
    BITMAPDATA locked;
    HANDLE held;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();

    image = make(1, 1, 0x26200a);
    save_as("missing_dir", image, MISSING, &BMP_ENCODER, NULL);
    save_as("empty_name", image, EMPTY, &BMP_ENCODER, NULL);
    save_as("unknown_encoder", image, WIDE, &OTHER, NULL);
    save_as("no_parameters", image, WIDE, &BMP_ENCODER, none);
    save("first", image);
    save("second", image);
    GdipDisposeImage(image);

    for (i = 0; i < sizeof KINDS / sizeof KINDS[0]; i++) {
        once(KINDS[i].name, make(5, 3, KINDS[i].format));
    }

    once("argb1555", make(4, 3, 0x61007));

    image = make(3, 2, 0x21808);
    GdipBitmapSetResolution(image, 0x43160000u, 0x42910000u);
    save("resolution", image);
    save_as("null_name", image, NULL, &BMP_ENCODER, NULL);
    save_as("null_encoder", image, WIDE, NULL, NULL);
    save_as("null_image", NULL, WIDE, &BMP_ENCODER, NULL);
    GdipDisposeImage(image);

    once("wide_stride", over(3, 2, 20, 0x21808));
    once("negative_stride", over(3, 2, -20, 0x21808));
    once("wide_stride_argb", over(2, 2, 16, 0x26200a));
    once("wide_stride_555", over(3, 2, 16, 0x21005));
    once("wide_stride_1555", over(4, 2, 16, 0x61007));

    image = NULL;
    GdipCreateBitmapFromScan0(3, 2, 0, 0x21808, NULL, &image);
    GdipBitmapSetPixel(image, 0, 0, 0xff102030u);
    GdipBitmapSetPixel(image, 2, 1, 0x80405060u);
    once("own_pixels", image);

    image = over(3, 2, 12, 0x21808);
    GdipBitmapLockBits(image, NULL, 3, 0x26200a, &locked);
    ((DWORD *)locked.scan0)[0] = 0xff112233u;
    save("locked", image);
    GdipBitmapUnlockBits(image, &locked);
    once("unlocked", image);

    image = make(1, 1, 0x26200a);
    say("over_old_file");
    end_line();
    fill();
    SetLastError(MARK);
    say_status(GdipSaveImageToFile(image, WIDE, &BMP_ENCODER, NULL));
    end_line();
    dump(NARROW);
    say("unknown_over_old_file");
    end_line();
    fill();
    SetLastError(MARK);
    say_status(GdipSaveImageToFile(image, WIDE, &OTHER, NULL));
    end_line();
    dump(NARROW);
    say("shared_by_none");
    end_line();
    fill();
    held = CreateFileA(NARROW, 0x80000000u, 0, NULL, 3, 0, NULL);
    SetLastError(MARK);
    say_status(GdipSaveImageToFile(image, WIDE, &BMP_ENCODER, NULL));
    end_line();
    CloseHandle(held);
    dump(NARROW);
    GdipSaveImageToFile(image, WIDE, &BMP_ENCODER, NULL);
    SetLastError(MARK);
    say_status(GdipLoadImageFromFile(WIDE, &loaded));
    end_line();
    say("onto_its_own_file");
    end_line();
    SetLastError(MARK);
    say_status(GdipSaveImageToFile(loaded, WIDE, &BMP_ENCODER, NULL));
    end_line();
    say("loaded_elsewhere");
    end_line();
    SetLastError(MARK);
    say_status(GdipSaveImageToFile(loaded, SECOND, &BMP_ENCODER, NULL));
    end_line();
    dump("sake_s2.bmp");
    DeleteFileA("sake_s2.bmp");
    GdipDisposeImage(loaded);
    DeleteFileA(NARROW);
    GdipDisposeImage(image);
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
