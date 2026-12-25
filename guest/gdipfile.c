#include "gdiplus.h"
#include "wicfiles.h"
#include "gdipimages.h"

IMPORT DWORD WINAPI GdipLoadImageFromFile(const unsigned short *name, GPOBJ *image);
IMPORT DWORD WINAPI GdipLoadImageFromFileICM(const unsigned short *name, GPOBJ *image);
IMPORT DWORD WINAPI GdipCreateBitmapFromFile(const unsigned short *name, GPOBJ *image);
IMPORT DWORD WINAPI GdipCreateBitmapFromFileICM(const unsigned short *name, GPOBJ *image);
IMPORT DWORD WINAPI GdipCloneImage(GPOBJ image, GPOBJ *clone);
IMPORT DWORD WINAPI GdipGetImageType(GPOBJ image, DWORD *type);
IMPORT DWORD WINAPI GdipGetImagePixelFormat(GPOBJ image, DWORD *format);
IMPORT DWORD WINAPI GdipGetImageWidth(GPOBJ image, DWORD *value);
IMPORT DWORD WINAPI GdipGetImageFlags(GPOBJ image, DWORD *value);
IMPORT DWORD WINAPI GdipBitmapGetPixel(GPOBJ image, int x, int y, DWORD *color);
IMPORT DWORD WINAPI GdipBitmapSetPixel(GPOBJ image, int x, int y, DWORD color);
IMPORT DWORD WINAPI GdipDisposeImage(GPOBJ image);
IMPORT void *WINAPI CreateFileW(const unsigned short *name, DWORD access, DWORD share, void *a, DWORD disposition, DWORD flags, void *t);
IMPORT BOOL WINAPI DeleteFileW(const unsigned short *name);
IMPORT BOOL WINAPI CloseHandle(void *h);
IMPORT BOOL WINAPI CreateDirectoryW(const unsigned short *name, void *a);
IMPORT DWORD WINAPI SetFileAttributesW(const unsigned short *name, DWORD a);

#define NOHANDLE ((void *)(SIZE_T)-1)
static const unsigned short good[] = {'a', '.', 'b', 'm', 'p', 0}, bad[] = {'j', 0}, none[] = {'n', 0}, empty[] = {0},
    dir[] = {'d', 0}, under[] = {'n', '\\', 'a', 0}, wild[] = {'*', 0}, zero[] = {'z', 0}, ro[] = {'r', 0};

typedef DWORD(WINAPI *LOADER)(const unsigned short *, GPOBJ *);

static void make(const unsigned short *path, const unsigned char *data, DWORD size) {
    void *h = CreateFileW(path, 0x40000000u, 0, NULL, 2, 0x80, NULL);
    DWORD written;
    WriteFile(h, data, size, &written, NULL);
    CloseHandle(h);
}

static void opened(const char *what, DWORD access, DWORD share) {
    void *h;
    say(what);
    SetLastError(MARK);
    h = CreateFileW(good, access, share, NULL, 3, 0x80, NULL);
    say_dec(h != NOHANDLE);
    say(":");
    say_dec(GetLastError());
    if (h != NOHANDLE) CloseHandle(h);
}

static void shares(void) {
    opened(" r0=", 0x80000000u, 0);
    opened(" rr=", 0x80000000u, 1);
    opened(" rrw=", 0x80000000u, 3);
    opened(" wr=", 0x40000000u, 1);
    opened(" wrw=", 0x40000000u, 7);
    opened(" dr=", 0x10000u, 7);
}

static void attempt(const char *name, LOADER load, const unsigned short *path) {
    GPOBJ image = (GPOBJ)(SIZE_T)UNSET;
    DWORD status;
    say(name);
    SetLastError(MARK);
    status = load(path, &image);
    say("=");
    say_status(status);
    say(" image=");
    say_hex(image == NULL ? 0 : image == (GPOBJ)(SIZE_T)UNSET ? UNSET : 1);
    if (status == 0) GdipDisposeImage(image);
    say(" ");
}

static void four(const char *name, const unsigned short *path) {
    say(name);
    say(": ");
    attempt("L", GdipLoadImageFromFile, path);
    attempt("LI", GdipLoadImageFromFileICM, path);
    attempt("B", GdipCreateBitmapFromFile, path);
    attempt("BI", GdipCreateBitmapFromFileICM, path);
    end_line();
    gp_flush();
}

static void property(const char *name, DWORD(WINAPI *get)(GPOBJ, DWORD *), GPOBJ image) {
    DWORD v = UNSET;
    say(name);
    get(image, &v);
    say_hex(v);
}

static void described(const char *name, LOADER load) {
    GPOBJ image = (GPOBJ)(SIZE_T)UNSET;
    DWORD color = UNSET, status;
    say(name);
    SetLastError(MARK);
    status = load(good, &image);
    say("=");
    say_status(status);
    if (status == 0) {
        property(" type=", GdipGetImageType, image);
        property(" fmt=", GdipGetImagePixelFormat, image);
        property(" flags=", GdipGetImageFlags, image);
        property(" w=", GdipGetImageWidth, image);
        GdipBitmapGetPixel(image, 0, 0, &color);
        say(" px=");
        say_hex(color);
        shares();
        GdipDisposeImage(image);
        say(" freed");
        opened(" r0=", 0x80000000u, 0);
    }
    end_line();
    gp_flush();
}

void entry(void) {
    static unsigned char junk[64];
    DWORD token, k, at_ = 0;
    GPOBJ image = (GPOBJ)(SIZE_T)UNSET, clone = NULL;
    void *h;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    make(good, small, files[0].size);
    four("early-none", none);
    four("early-good", good);
    token = gp_start();
    four("null", NULL);
    say("nullout=");
    say_dec(GdipCreateBitmapFromFile(good, NULL));
    say(" ");
    say_dec(GdipCreateBitmapFromFileICM(NULL, NULL));
    say(" ");
    say_dec(GdipLoadImageFromFileICM(good, NULL));
    end_line();
    make(bad, junk, 64);
    make(zero, junk, 0);
    CreateDirectoryW(dir, NULL);
    four("junk", bad);
    four("zero", zero);
    four("none", none);
    four("under", under);
    four("empty", empty);
    four("dir", dir);
    four("wild", wild);
    make(ro, small, files[0].size);
    SetFileAttributesW(ro, 1);
    four("readonly", ro);
    SetFileAttributesW(ro, 0x80);
    h = CreateFileW(good, 0x40000000u, 3, NULL, 3, 0x80, NULL);
    four("writer-open", good);
    CloseHandle(h);
    h = CreateFileW(good, 0x80000000u, 0, NULL, 3, 0x80, NULL);
    four("exclusive-open", good);
    CloseHandle(h);
    h = CreateFileW(good, 0x10000u, 7, NULL, 3, 0x80, NULL);
    four("delete-open", good);
    CloseHandle(h);
    for (k = 0; k < sizeof extras / sizeof extras[0]; k++) {
        make(good, more + at_, extras[k].size);
        at_ += extras[k].size;
        say(extras[k].name);
        say(" ");
        described("L", GdipLoadImageFromFile);
        say(extras[k].name);
        say(" ");
        described("B", GdipCreateBitmapFromFile);
    }
    make(good, small, files[0].size);
    say("clone=");
    GdipLoadImageFromFile(good, &image);
    say_dec(GdipCloneImage(image, &clone));
    GdipDisposeImage(image);
    opened(" r0=", 0x80000000u, 0);
    say(" set=");
    say_dec(GdipBitmapSetPixel(clone, 0, 0, 0xff000000u));
    opened(" r0=", 0x80000000u, 0);
    GdipDisposeImage(clone);
    opened(" r0=", 0x80000000u, 0);
    end_line();
    say("set=");
    GdipCreateBitmapFromFile(good, &image);
    say_dec(GdipBitmapSetPixel(image, 0, 0, 0xff000000u));
    opened(" r0=", 0x80000000u, 0);
    GdipDisposeImage(image);
    end_line();
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
