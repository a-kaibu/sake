/* 動く GIF のコマの切り替え、コマの次元、プロパティ。 */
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
static const unsigned char GIF[] = {71,73,70,56,57,97,4,0,2,0,145,3,0,255,0,0,0,255,0,0,0,255,255,255,255,33,255,11,78,69,84,83,67,65,80,69,50,46,48,3,1,5,0,0,33,249,4,4,10,0,0,0,44,0,0,0,0,4,0,2,0,0,2,5,4,8,48,97,82,0,33,249,4,9,20,0,3,0,44,1,0,0,0,2,0,2,0,0,2,3,212,56,21,0,33,249,4,13,0,0,3,0,44,2,0,0,0,2,0,1,0,0,2,2,204,10,0,33,249,4,1,7,0,3,0,44,0,0,1,0,2,0,1,0,0,2,2,212,10,0,59};

static const DWORD TIME[4] = {0x6aedbd6d, 0x418a3fb5, 0x457fa683, 0x72c89d22};
static const DWORD PAGE[4] = {0x7462dc86, 0x4c7e6180, 0x73ee3f8e, 0x83a4a733};

static void pixels(GPOBJ image, int w, int h) {
    DWORD c; int x, y;
    for (y = 0; y < h; y++) for (x = 0; x < w; x++) { c = 0x1234; GdipBitmapGetPixel(image, x, y, &c); say(" "); say_hex(c); }
}

static void state(GPOBJ image) {
    DWORD f = 0, g = 0;
    GdipGetImagePixelFormat(image, &f); GdipGetImageFlags(image, &g); say(" "); say_hex(f); say(" "); say_hex(g); pixels(image, 4, 2); end_line(); gp_flush();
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

void entry(void) {
    DWORD token = gp_start(), i, count;
    GPOBJ image = 0, plain = 0; void *block, *stream = 0; unsigned char *to;
    out = GetStdHandle(STD_OUTPUT_HANDLE);

    block = GlobalAlloc(2, sizeof GIF); to = GlobalLock(block); for (i = 0; i < sizeof GIF; i++) to[i] = GIF[i]; GlobalUnlock(block);
    CreateStreamOnHGlobal(block, 1, &stream);
    say("load "); say_status(GdipLoadImageFromStream(stream, &image)); end_line();
    frames("gif", image);
    say("f0"); state(image);
    for (i = 1; i < 4; i++) { say("select "); say_status(GdipImageSelectActiveFrame(image, TIME, i)); state(image); }
    say("back "); say_status(GdipImageSelectActiveFrame(image, TIME, 1)); state(image);
    say("zero "); say_status(GdipImageSelectActiveFrame(image, TIME, 0)); state(image);
    say("skip "); say_status(GdipImageSelectActiveFrame(image, TIME, 3)); state(image);
    SetLastError(MARK); say("bad "); say_status(GdipImageSelectActiveFrame(image, TIME, 4)); say(" "); say_status(GdipImageSelectActiveFrame(image, PAGE, 0)); say(" "); say_status(GdipImageSelectActiveFrame(image, PAGE, 1)); state(image);
    { GPOBJ copy = 0; GdipImageSelectActiveFrame(image, TIME, 2); say("clone "); say_status(GdipCloneImage(image, &copy)); count = 0; GdipImageGetFrameCount(copy, TIME, &count); say(" "); say_dec(count); state(copy); say("cframe1 "); say_status(GdipImageSelectActiveFrame(copy, TIME, 1)); state(copy); GdipDisposeImage(copy); }
    GdipCreateBitmapFromScan0(4, 2, 0, ARGB, 0, &plain);
    frames("memory", plain);
    SetLastError(MARK); say("memory select "); say_status(GdipImageSelectActiveFrame(plain, PAGE, 0)); say(" "); say_status(GdipImageSelectActiveFrame(plain, PAGE, 1)); say(" "); say_status(GdipImageSelectActiveFrame(plain, TIME, 0)); end_line();
    SetLastError(MARK); say("null "); say_status(GdipImageGetFrameCount(0, PAGE, &count)); say(" "); say_status(GdipImageGetFrameCount(image, 0, &count)); say(" "); say_status(GdipImageGetFrameCount(image, PAGE, 0)); say(" "); say_status(GdipImageSelectActiveFrame(0, PAGE, 0)); say(" "); say_status(GdipImageSelectActiveFrame(image, 0, 0)); say(" "); say_status(GdipGetPropertyItemSize(image, 0x999, &count)); say(" "); say_status(GdipGetPropertyItem(image, 0x5100, 1, &count)); end_line(); gp_flush();


    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
