/* GDI+ の DrawString で、削った所に点を置く行の画素を測るゲスト。 */
#include "gdiplus.h"
#include "gdiptext.h"
#include "gdipbmp.h"
IMPORT DWORD WINAPI GdipCreateSolidFill(DWORD color, GPOBJ *made);
IMPORT DWORD WINAPI GdipDrawString(GPOBJ graphics, const U16 *text, int length, GPOBJ font, const REAL *rect, GPOBJ format, GPOBJ brush);
IMPORT DWORD WINAPI GdipDeleteStringFormat(GPOBJ format);
#define W 160
#define H 96
static DWORD px[H][W];
static GPOBJ image, graphics, brush;
static void two(DWORD v){static const char D[]="0123456789abcdef";char t[3];t[0]=D[v>>4&15];t[1]=D[v&15];t[2]=0;say(t);}
static void blank(DWORD c){int x,y;for(y=0;y<H;y++)for(x=0;x<W;x++)px[y][x]=c;}
/* 白と違う画素の範囲と中身 */
static void dump(DWORD back,int color){
  int x,y,x0=W,x1=-1,y0=H,y1=-1;
  for(y=0;y<H;y++)for(x=0;x<W;x++)if(px[y][x]!=back){if(x<x0)x0=x;if(x>x1)x1=x;if(y<y0)y0=y;if(y>y1)y1=y;}
  if(x1<0){say(" none");end_line();return;}
  say(" ");say_dec(x0);say(" ");say_dec(y0);say(" ");say_dec(x1+1);say(" ");say_dec(y1+1);end_line();
  for(y=y0;y<=y1;y++){for(x=x0;x<=x1;x++){DWORD p=px[y][x];if(color==2){say(" ");two(p>>24);two(p>>16);two(p>>8);two(p);}else if(color){say(" ");two(p>>16);two(p>>8);two(p);}
     else if((p&255)==(p>>8&255)&&(p&255)==(p>>16&255))two(255-(p&255));else say("!!");}
   end_line();}
}
static void open_canvas(DWORD format){GdipCreateBitmapFromScan0(W,H,W*4,format,(PIXEL_BYTE*)px,&image);GdipGetImageGraphicsContext(image,&graphics);GdipSetPageUnit(graphics,2);}
/* 書体、大きさ、書式の形 (削り方、位置、旗、下線)、描き方。 */
typedef struct { int face, size, trimming, align, flags, style, hint, width, height; } Case;
static const Case CASES[] = {
    {0, 16, 3, 0, 0x1000, 0, 1, 90, 40}, {0, 16, 4, 0, 0x1000, 0, 3, 90, 40}, {0, 24, 3, 1, 0x1000, 0, 5, 130, 60},
    {0, 24, 3, 2, 0x1000, 0, 1, 120, 60}, {0, 14, 3, 0, 0, 0, 1, 80, 40}, {0, 14, 4, 0, 0, 0, 3, 80, 40},
    {1, 16, 3, 0, 0x1000, 0, 1, 90, 40}, {1, 16, 4, 1, 0x1000, 0, 5, 100, 40}, {1, 20, 3, 0, 0x2000, 0, 3, 110, 30},
    {2, 16, 3, 0, 0x1000, 0, 3, 90, 40}, {2, 18, 4, 2, 0, 0, 5, 100, 48}, {0, 16, 3, 0, 0x1000, 4, 1, 90, 40},
    {0, 16, 3, 0, 0x1000, 8, 3, 90, 40}, {1, 12, 3, 0, 0x1000, 0, 1, 60, 24}, {0, 32, 4, 0, 0x1000, 0, 5, 150, 60},
    {2, 24, 3, 0, 0x1000, 0, 1, 140, 40},
};
void entry(void) {
    static const U16 *const names[] = {u"MS PGothic", u"MS UI Gothic", u"MS Gothic"};
    static const U16 text[] = u"The quick brown fox jumps over the lazy dog";
    GPOBJ family, font, format;
    DWORD token = gp_start();
    int k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    open_canvas(0x26200a);
    GdipCreateSolidFill(0xff000000u, &brush);
    for (k = 0; k < (int)(sizeof(CASES) / sizeof(CASES[0])); k++) {
        const Case *c = &CASES[k];
        REAL at[4] = {0x41226666, 0x4124cccd, 0, 0};
        at[2] = part(c->width, 0);
        at[3] = part(c->height, 0);
        GdipCreateFontFamilyFromName(names[c->face], NULL, &family);
        GdipCreateFont(family, part(c->size, 0), c->style, 2, &font);
        format = new_format(FALSE, (DWORD)c->flags);
        GdipSetStringFormatTrimming(format, c->trimming);
        GdipSetStringFormatAlign(format, c->align);
        blank(0xffffffffu);
        GdipSetTextRenderingHint(graphics, c->hint);
        GdipDrawString(graphics, text, -1, font, at, format, brush);
        say("d ");
        say_dec(k);
        dump(0xffffffffu, c->hint == 5);
        GdipDeleteStringFormat(format);
        GdipDeleteFont(font);
        gp_flush();
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
