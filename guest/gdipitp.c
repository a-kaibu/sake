/* GDI+ の DrawString で作る太字と斜体の字の画素を、書体の大きさと描き方ごとに測るゲスト。 */
#include "gdiplus.h"
#include "gdiptext.h"
#include "gdipbmp.h"
IMPORT DWORD WINAPI GdipCreateSolidFill(DWORD color, GPOBJ *made);
IMPORT DWORD WINAPI GdipDrawString(GPOBJ graphics, const U16 *text, int length, GPOBJ font, const REAL *rect, GPOBJ format, GPOBJ brush);
IMPORT DWORD WINAPI GdipSetTextContrast(GPOBJ graphics, DWORD value);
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
/* 測る描き方の最後の番号。 */
static int last_hint(void) { return 5; }
void entry(void) {
    static const U16 *const names[] = {u"MS PGothic", u"MS UI Gothic"};
    static const U16 *const text[] = {u"Quick fox", u"0123458/%", u"\u3042y{j}"};
    static const int size[] = {12, 16, 24, 32, 48};
    GPOBJ family, font;
    DWORD token = gp_start();
    int s, k, style, hint, f;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    
    (void)new_format;
    open_canvas(0x26200a);
    GdipCreateSolidFill(0xff000000u, &brush);
    for (f = 0; f < 2; f++) for (s = 0; s < 5; s++) {
        GdipCreateFontFamilyFromName(names[f], NULL, &family);
        for (style = 2; style < 3; style++) {
            REAL at[4] = {0x41226666, 0x4124cccd, 0, 0}, box[4] = {0, 0, 0, 0};
            GdipCreateFont(family, part(size[s], 0), style, 2, &font);
            for (k = 0; k < 3; k++) {
                GdipMeasureString(graphics, text[k], -1, font, at, NULL, box, NULL, NULL);
                say("m ");
                say_dec(f);
                say("_");
                say_dec(size[s]);
                say(" ");
                say_dec(style);
                say(" ");
                say_dec(k);
                say(" w=");
                say_hex(*(DWORD *)&box[2]);
                say(" h=");
                say_hex(*(DWORD *)&box[3]);
                end_line();
                for (hint = 3; hint <= last_hint(); hint += 2) {
                    blank(0xffffffffu);
                    GdipSetTextRenderingHint(graphics, hint);
                    GdipDrawString(graphics, text[k], -1, font, at, NULL, brush);
                    say("d ");
                    say_dec(f);
                    say("_");
                    say_dec(size[s]);
                    say(" ");
                    say_dec(style);
                    say(" ");
                    say_dec(k);
                    say(" ");
                    say_dec(hint);
                    dump(0xffffffffu, hint == 5);
                }
                gp_flush();
            }
            GdipDeleteFont(font);
        }
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
