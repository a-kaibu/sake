/* 動く GIF のコマ、AddPathRectangles、CreateBitmapFromGdiDib。 */
#include "gdiplus.h"
#include "gdipbmp.h"
int _fltused;
IMPORT long WINAPI CreateStreamOnHGlobal(void *memory, DWORD delete_on_release, void **stream);
IMPORT void *WINAPI GlobalAlloc(unsigned flags, DWORD size);
IMPORT void *WINAPI GlobalLock(void *memory);
IMPORT BOOL WINAPI GlobalUnlock(void *memory);
IMPORT DWORD WINAPI GdipLoadImageFromStream(void *stream, GPOBJ *image);
IMPORT DWORD WINAPI GdipImageGetFrameDimensionsCount(GPOBJ image, DWORD *count);
IMPORT DWORD WINAPI GdipImageGetFrameDimensionsList(GPOBJ image, void *ids, DWORD count);
IMPORT DWORD WINAPI GdipImageGetFrameCount(GPOBJ image, const void *dimension, DWORD *count);
IMPORT DWORD WINAPI GdipImageSelectActiveFrame(GPOBJ image, const void *dimension, DWORD index);
IMPORT DWORD WINAPI GdipGetPropertyCount(GPOBJ image, DWORD *count);
IMPORT DWORD WINAPI GdipGetPropertyIdList(GPOBJ image, DWORD count, DWORD *list);
IMPORT DWORD WINAPI GdipGetPropertyItemSize(GPOBJ image, DWORD id, DWORD *size);
IMPORT DWORD WINAPI GdipGetPropertyItem(GPOBJ image, DWORD id, DWORD size, void *buffer);
IMPORT DWORD WINAPI GdipGetImagePixelFormat(GPOBJ image, DWORD *format);
IMPORT DWORD WINAPI GdipGetImageFlags(GPOBJ image, DWORD *value);
IMPORT DWORD WINAPI GdipGetImageWidth(GPOBJ image, DWORD *value);
IMPORT DWORD WINAPI GdipCreatePath(int fill, GPOBJ *path);
IMPORT DWORD WINAPI GdipDeletePath(GPOBJ path);
IMPORT DWORD WINAPI GdipAddPathRectangles(GPOBJ path, const float *rects, int count);
IMPORT DWORD WINAPI GdipAddPathRectanglesI(GPOBJ path, const int *rects, int count);
IMPORT DWORD WINAPI GdipGetPointCount(GPOBJ path, int *count);
IMPORT DWORD WINAPI GdipGetPathPoints(GPOBJ path, float *points, int count);
IMPORT DWORD WINAPI GdipGetPathTypes(GPOBJ path, unsigned char *types, int count);
IMPORT DWORD WINAPI GdipCreateBitmapFromGdiDib(const void *info, void *data, GPOBJ *image);
#include "gdipfrn.h"
#include "gdipfro.h"
IMPORT DWORD WINAPI GdipCloneImage(GPOBJ image, GPOBJ *copy);
IMPORT DWORD WINAPI GdipDisposeImage(GPOBJ image);
static const DWORD TIME[4] = {0x6aedbd6d, 0x418a3fb5, 0x457fa683, 0x72c89d22};
static const DWORD PAGE[4] = {0x7462dc86, 0x4c7e6180, 0x73ee3f8e, 0x83a4a733};



static void dims(const char *name, GPOBJ image) {
    DWORD n = 77, count = 77, ids[8] = {0};
    say(name); say(" dims "); say_status(GdipImageGetFrameDimensionsCount(image, &n)); say(" "); say_dec(n);
    say_status(GdipImageGetFrameDimensionsList(image, ids, n)); say_words(ids, 4);
    say(" time "); say_status(GdipImageGetFrameCount(image, TIME, &count)); say(" "); say_dec(count);
    count = 77; say(" page "); say_status(GdipImageGetFrameCount(image, PAGE, &count)); say(" "); say_dec(count); end_line();
    gp_flush();
}

static void frames(const char *name, GPOBJ image) {
    DWORD n = 77, count = 77, ids[8] = {0}, list[32] = {0}, i, j, size; static unsigned char buffer[600];
    say(name); say(" dims "); say_status(GdipImageGetFrameDimensionsCount(image, &n)); say(" "); say_dec(n);
    say_status(GdipImageGetFrameDimensionsList(image, ids, n)); say_words(ids, 4);
    say(" time "); say_status(GdipImageGetFrameCount(image, TIME, &count)); say(" "); say_dec(count);
    count = 77; say(" page "); say_status(GdipImageGetFrameCount(image, PAGE, &count)); say(" "); say_dec(count); end_line();
    n = 77; say("props "); say_status(GdipGetPropertyCount(image, &n)); say(" "); say_dec(n);
    say_status(GdipGetPropertyIdList(image, n, list)); say_words(list, n < 32 ? n : 0); end_line(); gp_flush();
    for (i = 0; i < n && i < 32; i++) {
        size = 0; say("p "); say_hex(list[i]); say(" "); say_status(GdipGetPropertyItemSize(image, list[i], &size)); say(" "); say_dec(size);
        if (size <= sizeof buffer) {
            DWORD *head = (DWORD *)buffer;
            say(" "); say_status(GdipGetPropertyItem(image, list[i], size, buffer)); say(" "); say_hex(head[0]); say(" "); say_dec(head[1]); say(" "); say_dec(head[2] & 0xffff); say(" v");
            for (j = 0; j < head[1] && j < 40; j++) { say(" "); say_dec(buffer[16 + j]); }
        }
        end_line(); gp_flush();
    }
}



static GPOBJ load(const unsigned char *data, DWORD size) {
    void *block = GlobalAlloc(2, size), *stream = 0; unsigned char *to = GlobalLock(block); DWORD i; GPOBJ image = 0;
    for (i = 0; i < size; i++) to[i] = data[i];
    GlobalUnlock(block); CreateStreamOnHGlobal(block, 1, &stream); GdipLoadImageFromStream(stream, &image); return image;
}
static void still(const char *name, GPOBJ image) {
    dims(name, image);
    SetLastError(MARK); say("select "); say_status(GdipImageSelectActiveFrame(image, PAGE, 0)); say(" "); say_status(GdipImageSelectActiveFrame(image, PAGE, 1)); say(" "); say_status(GdipImageSelectActiveFrame(image, TIME, 0)); end_line(); gp_flush();
}
static void nulls(GPOBJ image) {
    DWORD n = 77, ids[16] = {0}, list[32] = {0}, count = 77, buffer[16];
    SetLastError(MARK); say("nd "); say_status(GdipImageGetFrameDimensionsCount(0, &n)); say(" "); say_status(GdipImageGetFrameDimensionsCount(image, 0));
    say(" "); say_status(GdipImageGetFrameDimensionsList(0, ids, 1)); say(" "); say_status(GdipImageGetFrameDimensionsList(image, 0, 1)); say(" "); say_status(GdipImageGetFrameDimensionsList(image, ids, 0)); say(" "); say_status(GdipImageGetFrameDimensionsList(image, ids, 2)); say_words(ids, 8); end_line(); gp_flush();
    SetLastError(MARK); say("np "); say_status(GdipGetPropertyCount(0, &n)); say(" "); say_status(GdipGetPropertyCount(image, 0));
    say(" "); say_status(GdipGetPropertyIdList(0, 4, list)); say(" "); say_status(GdipGetPropertyIdList(image, 4, 0)); say(" "); say_status(GdipGetPropertyIdList(image, 3, list)); say(" "); say_status(GdipGetPropertyIdList(image, 5, list)); say_words(list, 6); say(" "); say_status(GdipGetPropertyIdList(image, 0, list)); end_line(); gp_flush();
    SetLastError(MARK); say("ni "); say_status(GdipGetPropertyItemSize(0, 0x5100, &count)); say(" "); say_status(GdipGetPropertyItemSize(image, 0x5100, 0)); say(" "); say_status(GdipGetPropertyItem(0, 0x5100, 24, buffer)); say(" "); say_status(GdipGetPropertyItem(image, 0x5100, 24, 0)); say(" "); say_status(GdipGetPropertyItem(image, 0x5100, 0, buffer)); say(" "); say_status(GdipImageGetFrameCount(image, 0, &count)); end_line(); gp_flush();
}
void entry(void) {
    DWORD token = gp_start();
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    
    { GPOBJ p = load(F_png, sizeof F_png), j = load(F_jpg, sizeof F_jpg), b = load(F_bmp, sizeof F_bmp), g = load(G_noloop, sizeof G_noloop);
      still("png", p); still("jpg", j); still("bmp", b); frames("bmp", b); nulls(g); }

    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
