/*
 * 複数行の文章を中央と下に寄せたときの、行の縦の位置。
 *
 * 一行は: 組 (em の大きさ << 16 | 寄せ << 12 | 高さの番号)、絵の要約。em は 24 と 17 画素、高さは 70 か 45 から 1/16 ずつ。
 */
#include "gdiplus.h"
#include "gdipshow.h"
int _fltused = 0;
static REAL B(float f) { union { float f; REAL r; } u; u.f = f; return u.r; }
void entry(void) {
    static const float EMS[2] = {24, 17};
    DWORD token; GPOBJ fam; int e, h, la;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = show_start();
    fam = named(u"MS Gothic");
    view(128, 96);
    for (e = 0; e < 2; e++) {
        GPOBJ font = new_font(fam, B(EMS[e]));
        const U16 *text = u"Ag\u6f22 bc\nd e";
        for (la = 1; la <= 2; la++) {
            GPOBJ format = new_format(0, 0x4000);
            GdipSetStringFormatLineAlign(format, la);
            for (h = 0; h <= 200; h++) {
                REAL at[4];
                at[0] = B(4); at[1] = B(2); at[2] = B(80); at[3] = B((e ? 45.0f : 70.0f) + h / 16.0f);
                one("c", e << 16 | la << 12 | h, 0, text, font, at, format, 4);
            }
        }
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
