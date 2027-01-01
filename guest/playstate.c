/*
 * SetMetaFileBitsEx が受けるバイト列と、PlayMetaFile の戻り値と、再生の後の DC の状態。引数は固定の場面。
 */
#include "answer.h"
#include "gdi.h"

typedef void *HMETAFILE;
typedef struct {
    LONG cx;
    LONG cy;
} SIZE;

IMPORT HMETAFILE WINAPI SetMetaFileBitsEx(UINT size, const BYTE *data);
IMPORT UINT WINAPI GetMetaFileBitsEx(HMETAFILE file, UINT size, void *data);
IMPORT BOOL WINAPI PlayMetaFile(HDC dc, HMETAFILE file);
IMPORT BOOL WINAPI DeleteMetaFile(HMETAFILE file);
IMPORT HDC WINAPI CreateCompatibleDC(HDC dc);
IMPORT HBITMAP WINAPI CreateCompatibleBitmap(HDC dc, int width, int height);
IMPORT HGDIOBJ WINAPI SelectObject(HDC dc, HGDIOBJ object);
IMPORT HGDIOBJ WINAPI GetStockObject(int index);
IMPORT HGDIOBJ WINAPI GetCurrentObject(HDC dc, UINT kind);
IMPORT HDC WINAPI GetDC(HWND window);
IMPORT int WINAPI SaveDC(HDC dc);
IMPORT BOOL WINAPI RestoreDC(HDC dc, int level);
IMPORT COLORREF WINAPI SetBkColor(HDC dc, COLORREF color);
IMPORT COLORREF WINAPI GetBkColor(HDC dc);
IMPORT COLORREF WINAPI GetTextColor(HDC dc);
IMPORT int WINAPI GetROP2(HDC dc);
IMPORT int WINAPI GetStretchBltMode(HDC dc);
IMPORT int WINAPI GetPolyFillMode(HDC dc);
IMPORT int WINAPI GetBkMode(HDC dc);
IMPORT int WINAPI GetMapMode(HDC dc);
IMPORT BOOL WINAPI GetWindowOrgEx(HDC dc, POINT *at);
IMPORT BOOL WINAPI GetWindowExtEx(HDC dc, SIZE *size);
IMPORT BOOL WINAPI GetViewportExtEx(HDC dc, SIZE *size);
IMPORT BOOL WINAPI GetCurrentPositionEx(HDC dc, POINT *at);
IMPORT COLORREF WINAPI GetPixel(HDC dc, int x, int y);

static WORD file[512];
static UINT used;
static HGDIOBJ first_pen, first_brush;

static void begin(void) {
    static const WORD header[9] = {1, 9, 0x300, 0, 0, 4, 0, 0, 0};
    UINT i;
    for (i = 0; i < 9; i++) {
        file[i] = header[i];
    }
    used = 9;
}

static void record(WORD function, const WORD *words_in, UINT count) {
    UINT i;
    file[used] = (WORD)(count + 3);
    file[used + 1] = 0;
    file[used + 2] = function;
    for (i = 0; i < count; i++) {
        file[used + 3 + i] = words_in[i];
    }
    used += count + 3;
}

static void one(WORD function, WORD a) {
    record(function, &a, 1);
}

static void two(WORD function, WORD a, WORD b) {
    WORD w[2] = {a, b};
    record(function, w, 2);
}

static void end(void) {
    record(0, NULL, 0);
    file[3] = (WORD)used;
    file[4] = 0;
}

static HMETAFILE made(const char *name, UINT bytes) {
    HMETAFILE handle;
    SetLastError(MARK);
    handle = SetMetaFileBitsEx(bytes, (const BYTE *)file);
    answered(name, handle != NULL);
    return handle;
}

static void accepted(const char *name, UINT bytes) {
    HMETAFILE handle = made(name, bytes);
    if (handle != NULL) {
        static DWORD got[32];
        DWORD i;
        for (i = 0; i < 32; i++) {
            got[i] = 0;
        }
        ANSWER(" size", GetMetaFileBitsEx(handle, 0, NULL));
        GetMetaFileBitsEx(handle, sizeof got, got);
        words(" bytes", got, 14);
        DeleteMetaFile(handle);
    }
}

static void simple(void) {
    begin();
    two(0x0214, 2, 1);
    two(0x0213, 4, 3);
    end();
}

static void shapes(void) {
    simple();
    accepted("ok", used * 2);
    accepted("size.minus2", used * 2 - 2);
    accepted("size.plus2", used * 2 + 2);
    accepted("size.17", 17);
    accepted("size.18", 18);
    accepted("size.0", 0);
    simple();
    file[0] = 0;
    accepted("type.0", used * 2);
    simple();
    file[0] = 2;
    accepted("type.2", used * 2);
    simple();
    file[0] = 3;
    accepted("type.3", used * 2);
    simple();
    file[1] = 8;
    accepted("header.8", used * 2);
    simple();
    file[1] = 10;
    accepted("header.10", used * 2);
    simple();
    file[2] = 0x100;
    accepted("version.100", used * 2);
    simple();
    file[2] = 0x200;
    accepted("version.200", used * 2);
    simple();
    file[3] = 100;
    accepted("total.100", used * 2);
    simple();
    file[3] = 12;
    accepted("total.12", used * 2);
    simple();
    file[3] = 0;
    accepted("total.0", used * 2);
    simple();
    file[6] = 0;
    file[7] = 0;
    accepted("largest.0", used * 2);
    simple();
    file[used] = 0x1234;
    file[used + 1] = 0x5678;
    accepted("tail", used * 2 + 4);
    simple();
    file[9] = 2;
    accepted("record.2", used * 2);
    simple();
    file[9] = 0;
    accepted("record.0", used * 2);
    simple();
    file[9] = 100;
    accepted("record.past", used * 2);
    simple();
    file[9] = 4;
    accepted("record.short", used * 2);
}

static HDC fresh(void) {
    HDC screen = GetDC(NULL);
    HDC dc = CreateCompatibleDC(screen);
    SelectObject(dc, CreateCompatibleBitmap(screen, 16, 16));
    return dc;
}

static void played(const char *name, HDC dc) {
    HMETAFILE handle = SetMetaFileBitsEx(used * 2, (const BYTE *)file);
    if (handle == NULL) {
        put(name);
        put(" refused\r\n");
        return;
    }
    ANSWER(name, PlayMetaFile(dc, handle));
    DeleteMetaFile(handle);
}

static void state(HDC dc) {
    POINT point;
    SIZE size;
    line(" map", GetMapMode(dc));
    GetWindowOrgEx(dc, &point);
    words(" worg", &point, 2);
    GetWindowExtEx(dc, &size);
    words(" wext", &size, 2);
    GetViewportExtEx(dc, &size);
    words(" vext", &size, 2);
    line(" bkcolor", GetBkColor(dc));
    line(" textcolor", GetTextColor(dc));
    line(" rop2", GetROP2(dc));
    line(" stretch", GetStretchBltMode(dc));
    line(" polyfill", GetPolyFillMode(dc));
    line(" bkmode", GetBkMode(dc));
    GetCurrentPositionEx(dc, &point);
    words(" position", &point, 2);
    line(" pen.same", GetCurrentObject(dc, 1) == first_pen);
    line(" brush.same", GetCurrentObject(dc, 2) == first_brush);
    line(" level", SaveDC(dc));
    RestoreDC(dc, -1);
}

static void settings(void) {
    begin();
    one(0x0103, 8);
    two(0x020B, 7, 6);
    two(0x020C, 9, 10);
    two(0x0201, 0x3322, 0x11);
    two(0x0209, 0x6655, 0x44);
    one(0x0104, 7);
    one(0x0107, 3);
    one(0x0106, 2);
    one(0x0102, 1);
    two(0x0214, 12, 11);
    {
        WORD pen[5] = {0, 1, 0, 0x00FF, 0};
        WORD brush[4] = {0, 0xFF00, 0, 0};
        record(0x02FA, pen, 5);
        record(0x02FC, brush, 4);
    }
    one(0x012D, 0);
    one(0x012D, 1);
    end();
}

static void after(void) {
    HDC dc = fresh();
    first_pen = GetCurrentObject(dc, 1);
    first_brush = GetCurrentObject(dc, 2);
    settings();
    played("settings", dc);
    state(dc);

    dc = fresh();
    first_pen = GetCurrentObject(dc, 1);
    first_brush = GetCurrentObject(dc, 2);
    begin();
    record(0x001E, NULL, 0);
    two(0x0201, 0x3322, 0x11);
    end();
    played("save.only", dc);
    state(dc);

    dc = fresh();
    SetBkColor(dc, 0x111111);
    SaveDC(dc);
    SetBkColor(dc, 0x222222);
    begin();
    one(0x0127, 0xFFFF);
    end();
    played("restore.outer", dc);
    line(" bkcolor", GetBkColor(dc));
    line(" level", SaveDC(dc));

    dc = fresh();
    SetBkColor(dc, 0x111111);
    SaveDC(dc);
    begin();
    record(0x001E, NULL, 0);
    two(0x0201, 0x3322, 0x11);
    one(0x0127, 0xFFFF);
    one(0x0127, 0xFFFF);
    two(0x0209, 0x6655, 0x44);
    end();
    played("restore.twice", dc);
    line(" bkcolor", GetBkColor(dc));
    line(" textcolor", GetTextColor(dc));
    line(" level", SaveDC(dc));

    dc = fresh();
    SetBkColor(dc, 0x111111);
    SaveDC(dc);
    SetBkColor(dc, 0x222222);
    begin();
    one(0x0127, 1);
    end();
    played("restore.absolute", dc);
    line(" bkcolor", GetBkColor(dc));
    line(" level", SaveDC(dc));
}

static void eofs(void) {
    static const short inside[5] = {1, 3, 0, 0, 9};
    simple();
    file[used] = 3;
    file[used + 1] = 0;
    file[used + 2] = 0;
    accepted("two.eof", used * 2 + 6);
    simple();
    accepted("odd", used * 2 + 1);
    begin();
    record(0x626, (const WORD *)inside, 5);
    two(0x0214, 2, 1);
    end();
    accepted("inside.escape", used * 2);
}

static void colored(HDC dc, const char *name) {
    played(name, dc);
    line(" bkcolor", GetBkColor(dc));
    line(" textcolor", GetTextColor(dc));
    line(" level", SaveDC(dc));
}

static void below(void) {
    HDC dc = fresh();
    SetBkColor(dc, 0x111111);
    SaveDC(dc);
    begin();
    one(0x0127, 0xFFFF);
    two(0x0209, 0x6655, 0x44);
    end();
    colored(dc, "below.once");

    dc = fresh();
    SetBkColor(dc, 0x111111);
    SaveDC(dc);
    SetBkColor(dc, 0x222222);
    SaveDC(dc);
    begin();
    one(0x0127, 1);
    record(0x001E, NULL, 0);
    two(0x0209, 0x6655, 0x44);
    end();
    colored(dc, "below.save.after");

    dc = fresh();
    begin();
    record(0x001E, NULL, 0);
    one(0x0127, 0xFFFF);
    one(0x0127, 0xFFFF);
    two(0x0209, 0x6655, 0x44);
    end();
    colored(dc, "nothing.twice");
}

static void objects(void) {
    HDC dc = fresh();
    WORD pen[5] = {0, 1, 0, 0x00FF, 0};
    first_pen = GetCurrentObject(dc, 1);
    begin();
    file[5] = 0;
    record(0x02FA, pen, 5);
    two(0x0201, 0x3322, 0x11);
    end();
    played("no.slots", dc);
    line(" bkcolor", GetBkColor(dc));
    line(" pen.same", GetCurrentObject(dc, 1) == first_pen);

    SetBkColor(dc, 0);
    begin();
    file[5] = 1;
    record(0x02FA, pen, 5);
    one(0x012D, 0);
    one(0x01F0, 0);
    two(0x0201, 0x3322, 0x11);
    end();
    played("delete.selected", dc);
    line(" bkcolor", GetBkColor(dc));
    line(" pen.same", GetCurrentObject(dc, 1) == first_pen);

    SetBkColor(dc, 0);
    begin();
    one(0x012D, 0x8007);
    two(0x0201, 0x3322, 0x11);
    end();
    played("select.stock", dc);
    line(" bkcolor", GetBkColor(dc));
    line(" pen.same", GetCurrentObject(dc, 1) == first_pen);

    SetBkColor(dc, 0);
    begin();
    one(0x0201, 0x3322);
    end();
    played("color.short", dc);
    line(" bkcolor", GetBkColor(dc));

    SetBkColor(dc, 0);
    begin();
    record(0x0999, NULL, 0);
    two(0x0201, 0x3322, 0x11);
    end();
    played("unknown.empty", dc);
    line(" bkcolor", GetBkColor(dc));

    SetBkColor(dc, 0);
    begin();
    two(0x0201, 0x3322, 0x11);
    end();
    file[9] = 100;
    played("past", dc);
    line(" bkcolor", GetBkColor(dc));

    SetBkColor(dc, 0);
    begin();
    two(0x0201, 0x3322, 0x11);
    end();
    file[9] = 2;
    played("record.two", dc);
    line(" bkcolor", GetBkColor(dc));
}

static void bad(void) {
    HDC dc = fresh();
    HMETAFILE handle;
    begin();
    end();
    played("empty", dc);
    begin();
    one(0x0999, 1);
    two(0x0201, 0x3322, 0x11);
    end();
    played("unknown", dc);
    line(" bkcolor", GetBkColor(dc));
    SetBkColor(dc, 0);
    begin();
    one(0x012D, 5);
    two(0x0201, 0x3322, 0x11);
    end();
    played("select.missing", dc);
    line(" bkcolor", GetBkColor(dc));
    SetBkColor(dc, 0);
    begin();
    one(0x01F0, 5);
    two(0x0201, 0x3322, 0x11);
    end();
    played("delete.missing", dc);
    line(" bkcolor", GetBkColor(dc));
    SetBkColor(dc, 0);
    begin();
    one(0x0127, 0xFFFF);
    two(0x0201, 0x3322, 0x11);
    end();
    played("restore.nothing", dc);
    line(" bkcolor", GetBkColor(dc));
    SetBkColor(dc, 0);
    simple();
    handle = SetMetaFileBitsEx(used * 2, (const BYTE *)file);
    ANSWER("play.nulldc", PlayMetaFile(NULL, handle));
    ANSWER("play.brushdc", PlayMetaFile((HDC)GetStockObject(0), handle));
    ANSWER("play.nullfile", PlayMetaFile(dc, NULL));
    ANSWER("play.brushfile", PlayMetaFile(dc, (HMETAFILE)GetStockObject(0)));
    ANSWER("delete", DeleteMetaFile(handle));
    ANSWER("play.deleted", PlayMetaFile(dc, handle));
    ANSWER("delete.again", DeleteMetaFile(handle));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    shapes();
    after();
    bad();
    eofs();
    below();
    objects();
    ExitProcess(42);
}
