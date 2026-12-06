/*
 * 論理フォントの縦断シナリオ (gdi32 の CreateFontIndirectA・GetObjectA・GetObjectType・DeleteObject)。吉里吉里2
 * (VCL の Forms の初期化) は SPI_GETNONCLIENTMETRICS の lfMessageFont ("Segoe UI"、高さ -12、太さ 400、
 * DEFAULT_CHARSET、CLEARTYPE_QUALITY) を CreateFontIndirectA で作る。
 *
 * - 吉里吉里2 と同じ LOGFONTA と、高さ 0・正、傾き 900、太さ 0・1000・1001、斜体・下線・取り消し線に 0 と 1 の他の値、
 *   文字集合 0・128・255、精度と品質の範囲の外の値、空の名前、31 文字と 32 文字 (NUL 無し) の名前、名前の NUL の後ろの
 *   文字で作り、GetObjectType と GetObjectA (大きさ 60) で読み戻す。
 * - 同じ LOGFONTA から二度作ると別のハンドルか。
 * - GetObjectA の大きさ: NULL の出力先、0・27・28・29・59・61・92・124。
 * - CreateFontIndirectA(NULL)、DeleteObject とその二度目、消したフォントの GetObjectA。
 *
 * GetObjectA の名前の NUL の後ろは書いても、その中身はスタックの残りでありうるので書かない (名前を NUL まで書く)。
 * 各行の前に最後のエラーを 1234 にし、値と最後のエラーを書く。
 */
#include "out.h"
#include "gdi.h"

typedef struct {
    LONG height;
    LONG width;
    LONG escapement;
    LONG orientation;
    LONG weight;
    BYTE italic;
    BYTE underline;
    BYTE strike_out;
    BYTE char_set;
    BYTE out_precision;
    BYTE clip_precision;
    BYTE quality;
    BYTE pitch_and_family;
    char face[32];
} LOGFONTA;

IMPORT DWORD WINAPI GetObjectType(HGDIOBJ object);
IMPORT HGDIOBJ WINAPI CreateFontIndirectA(const LOGFONTA *font);

#define MARK 1234u

static unsigned char buffer[160];
static HGDIOBJ first;

static void mark(void) {
    SetLastError(MARK);
}

static void result(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

/* GetObjectA(font, size, buffer) の答えと、名前の前の 28 バイトを 4 バイトずつ、名前を NUL まで、書いた最後の位置を書く。 */
static void read_back(const char *name, HGDIOBJ object, int size, int with_buffer) {
    int i;
    int got;
    int last = -1;
    for (i = 0; i < 160; i++) {
        buffer[i] = 0xEE;
    }
    mark();
    got = GetObjectA(object, size, with_buffer ? buffer : NULL);
    result(name, (DWORD)got);
    if (!with_buffer) {
        return;
    }
    for (i = 0; i < 160; i++) {
        if (buffer[i] != 0xEE) {
            last = i;
        }
    }
    put("  words:");
    for (i = 0; i + 3 < 28 && i + 3 < size; i += 4) {
        put(" ");
        put_hex((DWORD)buffer[i] | (DWORD)buffer[i + 1] << 8 | (DWORD)buffer[i + 2] << 16 | (DWORD)buffer[i + 3] << 24);
    }
    if (size > 28) {
        put(" face=");
        for (i = 28; i < size && i < 60 && buffer[i] != 0; i++) {
            char text[2];
            text[0] = (char)buffer[i];
            text[1] = 0;
            put(text);
        }
        put(i < size && i < 60 ? " nul" : " cut");
    }
    put(" last=");
    put_hex((DWORD)last);
    put("\r\n");
}

static void base(LOGFONTA *font) {
    int i;
    unsigned char *bytes = (unsigned char *)font;
    for (i = 0; i < (int)sizeof(LOGFONTA); i++) {
        bytes[i] = 0;
    }
    font->height = -12;
    font->weight = 400;
    font->char_set = 1;
    font->quality = 5;
    font->face[0] = 'S';
    font->face[1] = 'e';
    font->face[2] = 'g';
    font->face[3] = 'o';
    font->face[4] = 'e';
    font->face[5] = ' ';
    font->face[6] = 'U';
    font->face[7] = 'I';
}

static HGDIOBJ create(const char *name, const LOGFONTA *font) {
    HGDIOBJ object;
    mark();
    object = CreateFontIndirectA(font);
    put(name);
    put(object == NULL ? " null" : object == first ? " first" : " handle");
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
    if (object != NULL) {
        mark();
        result("  type", GetObjectType(object));
        read_back("  get", object, 60, 1);
    }
    return object;
}

static void make(const char *name, LOGFONTA *font) {
    HGDIOBJ object = create(name, font);
    if (object != NULL) {
        DeleteObject(object);
    }
}

void entry(void) {
    LOGFONTA font;
    HGDIOBJ again;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);

    base(&font);
    first = create("krkr", &font);
    again = create("krkr.again", &font);
    DeleteObject(again);

    read_back("size.null", first, 60, 0);
    read_back("size.null0", first, 0, 0);
    read_back("size.0", first, 0, 1);
    read_back("size.27", first, 27, 1);
    read_back("size.28", first, 28, 1);
    read_back("size.29", first, 29, 1);
    read_back("size.59", first, 59, 1);
    read_back("size.61", first, 61, 1);
    read_back("size.92", first, 92, 1);
    read_back("size.124", first, 124, 1);

    base(&font);
    font.height = 0;
    make("height.0", &font);
    base(&font);
    font.height = 16;
    font.width = 7;
    make("height.16.width.7", &font);
    base(&font);
    font.width = -5;
    make("width.negative", &font);
    base(&font);
    font.escapement = 900;
    font.orientation = 450;
    make("escapement", &font);
    base(&font);
    font.weight = 0;
    make("weight.0", &font);
    base(&font);
    font.weight = 1000;
    make("weight.1000", &font);
    base(&font);
    font.weight = 1001;
    make("weight.1001", &font);
    base(&font);
    font.weight = -1;
    make("weight.negative", &font);
    base(&font);
    font.italic = 2;
    font.underline = 0x80;
    font.strike_out = 0xFF;
    make("flags", &font);
    base(&font);
    font.char_set = 0;
    make("charset.0", &font);
    base(&font);
    font.char_set = 128;
    make("charset.128", &font);
    base(&font);
    font.char_set = 255;
    make("charset.255", &font);
    base(&font);
    font.out_precision = 0xFF;
    font.clip_precision = 0xFF;
    font.quality = 0xFF;
    font.pitch_and_family = 0xFF;
    make("precision.ff", &font);
    base(&font);
    font.face[0] = 0;
    make("face.empty", &font);
    base(&font);
    font.face[8] = 0;
    font.face[9] = 'X';
    font.face[10] = 'Y';
    make("face.after_nul", &font);
    base(&font);
    for (i = 0; i < 31; i++) {
        font.face[i] = (char)('a' + i % 26);
    }
    font.face[31] = 0;
    make("face.31", &font);
    for (i = 0; i < 32; i++) {
        font.face[i] = (char)('A' + i % 26);
    }
    make("face.32", &font);

    mark();
    result("null", (DWORD)CreateFontIndirectA(NULL));
    mark();
    result("delete", (DWORD)DeleteObject(first));
    mark();
    result("delete.again", (DWORD)DeleteObject(first));
    read_back("deleted", first, 60, 1);
    mark();
    result("deleted.type", GetObjectType(first));
    ExitProcess(42);
}
