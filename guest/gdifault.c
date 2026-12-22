/*
 * NULL の番地を渡したときの gdi32 と msimg32 の残りの関数の縦断シナリオ。
 *
 * 利用者の側で読み書きする関数はアクセス違反、カーネルの側で読み書きする関数は失敗の値で戻る。例外の番号と番地 (小さい
 * 値だけ) と、戻ったときの答えと最後のエラーを書く。
 */
#include "sehseen.h"
#include "answer.h"
#include "paint.h"

typedef struct {
    LONG x;
    LONG y;
    WORD color[4];
} VERTEX;

IMPORT HBITMAP WINAPI CreateBitmapIndirect(const void *bitmap);
IMPORT HBITMAP WINAPI CreateCompatibleBitmap(HDC dc, int width, int height);
IMPORT HBITMAP WINAPI CreateDIBitmap(HDC dc, const BITMAPINFOHEADER *header, DWORD init, const void *bits, const void *info, UINT usage);
IMPORT BOOL WINAPI PolyPolyline(HDC dc, const POINT *points, const DWORD *counts, DWORD count);
IMPORT BOOL WINAPI GetDCOrgEx(HDC dc, POINT *out);
IMPORT BOOL WINAPI SetBitmapDimensionEx(HBITMAP bitmap, int cx, int cy, void *old);
IMPORT BOOL WINAPI GetBitmapDimensionEx(HBITMAP bitmap, void *out);
IMPORT BOOL WINAPI TranslateCharsetInfo(DWORD *source, void *info, DWORD flags);
IMPORT BOOL WINAPI GradientFill(HDC dc, const VERTEX *vertices, DWORD count, const void *mesh, DWORD meshes, DWORD mode);
IMPORT BOOL WINAPI AnimatePalette(HANDLE palette, UINT start, UINT count, const void *entries);
IMPORT HANDLE WINAPI CreateHalftonePalette(HDC dc);

IMPORT int WINAPI SetICMMode(HDC dc, int mode);

static HDC dc;
static HDC screen;
static HBITMAP bitmap;
static HANDLE palette;
static BITMAPINFOHEADER header;
static DWORD room[16];
static int which;
static DWORD answer;
static DWORD code;
static DWORD kind;
static DWORD where;

static int __cdecl caught(ExceptionRecord *record, Registration *frame, Context *context, void *dispatcher) {
    (void)context;
    (void)dispatcher;
    code = record->code;
    kind = record->info[0];
    where = record->info[1];
    unwind_to(frame, record, 0);
    resume_at(frame);
}

static void body(void) {
    static const POINT points[] = {{0, 0}, {1, 1}};
    static const DWORD two = 2;
    static const VERTEX vertices[] = {{0, 0, {0, 0, 0, 0}}, {2, 2, {0, 0, 0, 0}}};
    static const DWORD pair[] = {0, 1};
    switch (which) {
    case 0: answer = CreateBitmapIndirect(NULL) != NULL; break;
    case 1: answer = CreateDIBitmap(screen, NULL, 0, NULL, NULL, 0) != NULL; break;
    case 2: answer = CreateDIBitmap(screen, NULL, 0, NULL, &header, 0) != NULL; break;
    case 3: answer = CreateDIBitmap(screen, &header, 4, NULL, &header, 0) != NULL; break;
    case 4: answer = CreateDIBitmap(screen, &header, 4, room, NULL, 0) != NULL; break;
    case 5: answer = (DWORD)PolyPolyline(dc, NULL, &two, 1); break;
    case 6: answer = (DWORD)PolyPolyline(dc, points, NULL, 1); break;
    case 7: answer = (DWORD)GetDCOrgEx(dc, NULL); break;
    case 8: answer = (DWORD)GetBitmapDimensionEx(bitmap, NULL); break;
    case 9: answer = (DWORD)SetBitmapDimensionEx(bitmap, 1, 2, (void *)8); break;
    case 10: answer = (DWORD)GetBitmapDimensionEx(bitmap, room); break;
    case 11: answer = (DWORD)TranslateCharsetInfo((DWORD *)0x80, NULL, 1); break;
    case 12: answer = (DWORD)TranslateCharsetInfo((DWORD *)7, NULL, 1); break;
    case 13: answer = (DWORD)TranslateCharsetInfo(NULL, room, 3); break;
    case 14: answer = (DWORD)GradientFill(dc, NULL, 2, pair, 1, 0); break;
    case 15: answer = (DWORD)GradientFill(dc, vertices, 2, NULL, 1, 0); break;
    case 16: answer = (DWORD)AnimatePalette(palette, 0, 2, NULL); break;
    default: answer = 0; break;
    }
}

/* 32 ビットの DIB セクションを選んだメモリ DC。 */
static HDC section_dc(void) {
    static BITMAPINFO256 info;
    LPVOID bits;
    HDC memory = CreateCompatibleDC(NULL);
    info.header.size = 40;
    info.header.width = 2;
    info.header.height = 2;
    info.header.planes = 1;
    info.header.bit_count = 32;
    SelectObject(memory, CreateDIBSection(NULL, &info, 0, &bits, NULL, 0));
    return memory;
}

void entry(void) {
    static const char *const names[] = {
        "bitmapindirect.null", "dibitmap.header", "dibitmap.header.info", "dibitmap.bits", "dibitmap.info", "polypolyline.points", "polypolyline.counts", "dcorg.out",
        "dimension.out", "dimension.old", "dimension.after", "charset.out", "charset.out.unknown", "charset.signature", "gradient.vertices", "gradient.mesh", "animate.entries",
    };
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    screen = GetDC(NULL);
    dc = CreateCompatibleDC(NULL);
    bitmap = CreateCompatibleBitmap(screen, 4, 4);
    palette = CreateHalftonePalette(NULL);
    SelectObject(dc, bitmap);
    header.size = 40;
    header.width = 2;
    header.height = 2;
    header.planes = 1;
    header.bit_count = 32;
    for (which = 0; which < (int)(sizeof names / sizeof names[0]); which++) {
        Registration frame;
        SetLastError(MARK);
        if (attempt(&frame, caught, body)) {
            put(names[which]);
            put(" raised=");
            put_hex(code);
            put(" kind=");
            put_hex(kind);
            put(" at=");
            put_hex(where < 0x10000 ? where : 0xFFFFFFFFu);
            put("\r\n");
        } else {
            answered(names[which], answer);
        }
    }
    words("dimension", room, 2);
    /* 色の管理が初めに働く DC と、その後の DIB の DC。 */
    ANSWER("icm.first", SetICMMode(dc, 2));
    ANSWER("icm.section", SetICMMode(section_dc(), 2));
    ANSWER("icm.section.again", SetICMMode(section_dc(), 2));
    ANSWER("icm.second", SetICMMode(CreateCompatibleDC(NULL), 2));
    ExitProcess(42);
}
