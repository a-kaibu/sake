/*
 * GDI+ の描く先の状態の保存と復元 (GdipSaveGraphics・GdipRestoreGraphics) と入れ物
 * (GdipBeginContainer2・GdipEndContainer) を確かめる。
 *
 * 状態の番号は実機で呼ぶたびに違うので出さず、設定の読み戻しで何が戻ったかを出す。
 */
#define OUT_HELD 16384
#include "gdiplus.h"
#include "gdipbmp.h"
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteGraphics(GPOBJ g);
IMPORT DWORD WINAPI GdipSaveGraphics(GPOBJ g, DWORD *state);
IMPORT DWORD WINAPI GdipRestoreGraphics(GPOBJ g, DWORD state);
IMPORT DWORD WINAPI GdipBeginContainer2(GPOBJ g, DWORD *state);
IMPORT DWORD WINAPI GdipEndContainer(GPOBJ g, DWORD state);
IMPORT DWORD WINAPI GdipSetCompositingQuality(GPOBJ g, int v);
IMPORT DWORD WINAPI GdipGetCompositingQuality(GPOBJ g, int *v);
IMPORT DWORD WINAPI GdipSetInterpolationMode(GPOBJ g, int v);
IMPORT DWORD WINAPI GdipGetInterpolationMode(GPOBJ g, int *v);
IMPORT DWORD WINAPI GdipSetTextRenderingHint(GPOBJ g, int v);
IMPORT DWORD WINAPI GdipGetTextRenderingHint(GPOBJ g, int *v);
IMPORT DWORD WINAPI GdipSetSmoothingMode(GPOBJ g, int v);
IMPORT DWORD WINAPI GdipGetSmoothingMode(GPOBJ g, int *v);
IMPORT DWORD WINAPI GdipSetPageUnit(GPOBJ g, int v);
IMPORT DWORD WINAPI GdipGetPageUnit(GPOBJ g, int *v);
IMPORT DWORD WINAPI GdipSetPageScale(GPOBJ g, REAL v);
IMPORT DWORD WINAPI GdipGetPageScale(GPOBJ g, REAL *v);
IMPORT DWORD WINAPI GdipSetTextContrast(GPOBJ g, DWORD v);
IMPORT DWORD WINAPI GdipGetTextContrast(GPOBJ g, DWORD *v);
IMPORT DWORD WINAPI GdipSetRenderingOrigin(GPOBJ g, int x, int y);
IMPORT DWORD WINAPI GdipGetRenderingOrigin(GPOBJ g, int *x, int *y);

static GPOBJ g, other;
static DWORD pixels[256];

static void num(DWORD v) {
    say(" ");
    say_hex(v);
}

/* 読み戻せる設定の全て */
static void show(const char *tag) {
    int q = 0x55, ip = 0x55, h = 0x55, s = 0x55, u = 0x55, x = 0x55, y = 0x55;
    REAL scale = 0x55;
    DWORD c = 0x55;
    GdipGetCompositingQuality(g, &q);
    GdipGetInterpolationMode(g, &ip);
    GdipGetTextRenderingHint(g, &h);
    GdipGetSmoothingMode(g, &s);
    GdipGetPageUnit(g, &u);
    GdipGetPageScale(g, &scale);
    GdipGetTextContrast(g, &c);
    GdipGetRenderingOrigin(g, &x, &y);
    say(tag);
    num((DWORD)q); num((DWORD)ip); num((DWORD)h); num((DWORD)s);
    num((DWORD)u); num(scale); num(c); num((DWORD)x); num((DWORD)y);
    end_line();
}

static void status(const char *tag, DWORD st) {
    say(tag);
    say("=");
    say_status(st);
    end_line();
}

/* 始めと違う設定にする。原点は at */
static void change(int at) {
    GdipSetCompositingQuality(g, 2);
    GdipSetInterpolationMode(g, 7);
    GdipSetTextRenderingHint(g, 4);
    GdipSetSmoothingMode(g, 4);
    GdipSetPageUnit(g, 2);
    GdipSetPageScale(g, 0x40000000);
    GdipSetTextContrast(g, 7);
    GdipSetRenderingOrigin(g, at, at);
}

void entry(void) {
    DWORD token = gp_start();
    DWORD a = 0, b = 0, c = 0, d = 0, z = 0xdead;
    GPOBJ image;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    GdipCreateBitmapFromScan0(16, 16, 64, 0x26200a, (PIXEL_BYTE *)pixels, &image);
    GdipGetImageGraphicsContext(image, &g);
    GdipGetImageGraphicsContext(image, &other);
    show("fresh");

    status("save-null-g", GdipSaveGraphics(NULL, &z));
    say("untouched"); num(z); end_line();
    status("save-null-out", GdipSaveGraphics(g, NULL));
    status("restore-null-g", GdipRestoreGraphics(NULL, 0));
    status("begin-null-g", GdipBeginContainer2(NULL, &z));
    status("begin-null-out", GdipBeginContainer2(g, NULL));
    status("end-null-g", GdipEndContainer(NULL, 0));

    status("save-a", GdipSaveGraphics(g, &a));
    change(1);
    show("after-a");
    status("save-b", GdipSaveGraphics(g, &b));
    GdipSetSmoothingMode(g, 3);
    GdipSetPageUnit(g, 4);
    status("save-c", GdipSaveGraphics(g, &c));
    say("distinct"); num(a != b); num(b != c); num(a != c); end_line();
    status("restore-on-other", GdipRestoreGraphics(other, b));
    show("kept");
    status("restore-b", GdipRestoreGraphics(g, b));
    show("restored-b");
    status("restore-c-after-b", GdipRestoreGraphics(g, c));
    status("restore-b-again", GdipRestoreGraphics(g, b));
    status("restore-junk", GdipRestoreGraphics(g, 0x12345));
    status("restore-0", GdipRestoreGraphics(g, 0));
    show("kept");
    status("restore-a", GdipRestoreGraphics(g, a));
    show("restored-a");

    change(2);
    status("begin-d", GdipBeginContainer2(g, &d));
    show("in-d");
    GdipSetSmoothingMode(g, 4);
    GdipSetRenderingOrigin(g, 5, 5);
    show("in-d-changed");
    status("save-in", GdipSaveGraphics(g, &b));
    status("restore-container-id", GdipRestoreGraphics(g, d));
    show("kept");
    status("end-save-id", GdipEndContainer(g, b));
    show("kept");
    status("end-d", GdipEndContainer(g, d));
    show("ended-d");
    status("restore-in-after-end", GdipRestoreGraphics(g, b));
    status("end-d-again", GdipEndContainer(g, d));
    show("kept");

    /* 下の保存を復元すると上の入れ物も消える */
    status("save-a2", GdipSaveGraphics(g, &a));
    GdipSetRenderingOrigin(g, 6, 6);
    status("begin-e", GdipBeginContainer2(g, &d));
    GdipSetSmoothingMode(g, 4);
    status("restore-a2", GdipRestoreGraphics(g, a));
    show("popped");
    status("end-e", GdipEndContainer(g, d));
    show("kept");

    /* 下の入れ物を終えると上の保存も消える */
    status("begin-f", GdipBeginContainer2(g, &d));
    change(7);
    status("save-f", GdipSaveGraphics(g, &a));
    change(8);
    status("begin-f2", GdipBeginContainer2(g, &b));
    status("end-f", GdipEndContainer(g, d));
    show("popped");
    status("restore-f", GdipRestoreGraphics(g, a));
    status("end-f2", GdipEndContainer(g, b));
    show("kept");

    GdipDeleteGraphics(g);
    GdipDeleteGraphics(other);
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
