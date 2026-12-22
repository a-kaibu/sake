/*
 * windowscodecs.dll の COM でない関数の測定: WICConvertBitmapSource、WICCreateImagingFactory_Proxy、メタデータの GUID と短い名前の
 * 対応 (WICMapGuidToShortName・WICMapShortNameToGuid・WICMapSchemaToName)。
 */
#include "wicmeta.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef HRESULT(WINAPI *CONVERT)(const GUID *, void *, void **);
typedef HRESULT(WINAPI *CREATE)(DWORD, void **);
typedef HRESULT(WINAPI *TO_NAME)(const GUID *, DWORD, WCHAR *, DWORD *);
typedef HRESULT(WINAPI *TO_GUID)(const WCHAR *, GUID *);
typedef HRESULT(WINAPI *SCHEMA)(const GUID *, WCHAR *, DWORD, WCHAR *, DWORD *);

static const char *const words[] = {"unknown", "ifd", "sub", "exif", "gps", "interop", "app0", "app1", "app13", "iptc", "irb", "8bimiptc", "8bimIPTC", "8bimResInfo",
    "8bimIPTCDigest", "xmp", "xmpstruct", "xmpbag", "xmpseq", "xmpalt", "logscrdesc", "imgdesc", "grctlext", "appext", "chrominance", "luminance", "com",
    "commentext", "thumb", "tEXt", "gAMA", "bKGD", "iTXt", "cHRM", "hIST", "iCCP", "sRGB", "tIME", "pHYs", "tRNS", "IHDR", "zTXt", "chunk", "heif", "heifprops", "anmf", "anim",
    "bmp", "png", "ico", "jpeg", "jpg", "tiff", "gif", "wmphoto", "wdp", "dds", "adng", "webp", "raw", "cur", "dng", "PNG", "Exif", "TEXT", "iptcdigest", "dhtdqt", "nothing", ""};
static const char *const schemas[] = {"http://ns.adobe.com/xap/1.0/", "http://ns.adobe.com/xap/1.0/rights/", "http://ns.adobe.com/xap/1.0/mm/", "http://ns.adobe.com/xap/1.0/bj/",
    "http://ns.adobe.com/xap/1.0/t/pg/", "http://ns.adobe.com/xmp/1.0/DynamicMedia/", "http://ns.adobe.com/pdf/1.3/", "http://ns.adobe.com/photoshop/1.0/",
    "http://ns.adobe.com/camera-raw-settings/1.0/", "http://ns.adobe.com/tiff/1.0/", "http://ns.adobe.com/exif/1.0/", "http://ns.adobe.com/exif/1.0/aux/",
    "http://purl.org/dc/elements/1.1/", "http://www.w3.org/1999/02/22-rdf-syntax-ns#", "http://ns.microsoft.com/photo/1.0/", "http://ns.microsoft.com/photo/1.2/",
    "http://ns.microsoft.com/photo/1.2/t/RegionInfo#", "http://ns.microsoft.com/photo/1.2/t/Region#", "http://iptc.org/std/Iptc4xmpCore/1.0/xmlns/", "adobe:ns:meta/", "adobe:ns:meta",
    "http://ns.adobe.com/xap/1.0/sType/ResourceRef#", "http://ns.adobe.com/xap/1.0/sType/ResourceEvent#", "http://ns.adobe.com/xap/1.0/g/img/", "xmp", "nothing", ""};

static HANDLE module;

static void convert(void) {
    CONVERT convert = (CONVERT)GetProcAddress(module, "WICConvertBitmapSource");
    static unsigned char pixels[256];
    DWORD i, k, room[16];
    void *bitmap = NULL, *made, *palette = NULL;
    static const GUID nothing = {0, 0, 0, {0}};
    static const DWORD colors[4] = {0xff102030u, 0xff405060u, 0x80708090u, 0x00a0b0c0u};
    for (i = 0; i < 256; i++) {
        pixels[i] = (unsigned char)(i * 37 + 11);
    }
    for (i = 0; i < FORMATS; i++) {
        put("from ");
        put(formats[i].name);
        put("\r\n");
        bitmap = NULL;
        CALL7(wic, NEW_BITMAP_MEMORY, 4, 2, &formats[i].guid, 32, 64, pixels, &bitmap);
        if (i >= FIRST_INDEXED) {
            CALL1(wic, NEW_PALETTE, &palette);
            CALL2(palette, PALETTE_CUSTOM, colors, 4);
            CALL1(bitmap, SET_PALETTE, palette);
            RELEASE(palette);
        }
        SetLastError(MARK);
        for (k = 0; k < FORMATS; k++) {
            if (k == F_CMYK || i == F_CMYK) {
                continue;
            }
            made = FILL;
            put("  to ");
            put(formats[k].name);
            show("", convert(&formats[k].guid, bitmap, &made));
            line("    out", placed(made));
            if (placed(made) == 1) {
                line("    same", made == bitmap);
                line("    references", references(made));
                line("    source references", references(bitmap));
                fill(room, 0xcc, sizeof room);
                SetLastError(MARK);
                if (k < FIRST_INDEXED || i == k) {
                    show("    pixels", CALL4(made, COPY_PIXELS, NULL, 32, 64, room));
                    bytes("     ", room, 64);
                }
                if (k >= FIRST_INDEXED && i != k) {
                    DWORD shown[256], count = 0, type = FILLED;
                    palette = NULL;
                    CALL1(wic, NEW_PALETTE, &palette);
                    SetLastError(MARK);
                    show("    palette", CALL1(made, COPY_PALETTE, palette));
                    CALL1(palette, PALETTE_TYPE, &type);
                    line("      type", type);
                    fill(shown, 0, sizeof shown);
                    CALL3(palette, PALETTE_COLORS, 256, shown, &count);
                    line("      count", count);
                    bytes("      colors", shown, 64);
                    RELEASE(palette);
                    SetLastError(MARK);
                    show("    pixels", CALL4(made, COPY_PIXELS, NULL, 32, 64, room));
                    bytes("     ", room, 64);
                }
                RELEASE(made);
            }
        }
        made = FILL;
        if (i % 7 == 0) {
            show("  to nothing", convert(&nothing, bitmap, &made));
            line("    out", placed(made));
        }
        RELEASE(bitmap);
        SetLastError(MARK);
    }
    CALL7(wic, NEW_BITMAP_MEMORY, 4, 2, &formats[F_BGRA].guid, 32, 64, pixels, &bitmap);
    SetLastError(MARK);
    made = FILL;
    put("null source\r\n");
    show("  answer", convert(&formats[F_BGRA].guid, NULL, &made));
    line("  out", placed(made));
    RELEASE(bitmap);
    bitmap = NULL;
    CALL1(wic, NEW_CONVERTER, &bitmap);
    SetLastError(MARK);
    made = FILL;
    show("not ready", convert(&formats[F_BGRA].guid, bitmap, &made));
    line("  out", placed(made));
    RELEASE(bitmap);
}

static void factories(void) {
    static const DWORD versions[] = {0x236, 0x237, 0x235, 0x238, 0, 1, 0xffffffffu, 0x10236};
    CREATE create = (CREATE)GetProcAddress(module, "WICCreateImagingFactory_Proxy");
    DWORD i;
    for (i = 0; i < 8; i++) {
        void *made = FILL, *other = FILL;
        line("version", versions[i]);
        show("  factory", create(versions[i], &made));
        line("    out", placed(made));
        if (placed(made) == 1) {
            line("    references", references(made));
            show("    two", QUERY(made, &IID_FACTORY2, &other));
            line("      out", placed(other));
            if (placed(other) == 1) {
                line("      same", made == other);
                RELEASE(other);
            }
            show("    again", create(versions[i], &other));
            line("      same", made == other);
            RELEASE(other);
            line("    release", RELEASE(made));
            SetLastError(MARK);
        }
        show("  null", create(versions[i], NULL));
    }
}

static void widened(WCHAR *to, const char *from) {
    while ((*to++ = (unsigned char)*from++) != 0) {
    }
}

static void names(void) {
    TO_NAME to_name = (TO_NAME)GetProcAddress(module, "WICMapGuidToShortName");
    TO_GUID to_guid = (TO_GUID)GetProcAddress(module, "WICMapShortNameToGuid");
    SCHEMA schema = (SCHEMA)GetProcAddress(module, "WICMapSchemaToName");
    static WCHAR name[128], space[128];
    /* 名前に似た字の並び。印字できる ASCII の他の字は、Windows が言葉として比べるので渡さない。 */
    static const char *const odd[] = {"ifd ", " ifd", "IFD", "Sub", "if", "i", "", "i-fd", "i'fd", "-ifd", "ifd-", "bkgd", "ifd2", "8bimiptcdigest"};
    static GUID found[sizeof words / sizeof *words], none;
    DWORD i, k, count;
    for (i = 0; i < sizeof words / sizeof *words; i++) {
        put("name ");
        put(words[i]);
        put("\r\n");
        widened(name, words[i]);
        fill(&found[i], 0xcc, 16);
        if (show("  guid", to_guid(name, &found[i])) == 0) {
            bytes("    is", &found[i], 16);
            count = FILLED;
            show("  size", to_name(&found[i], 0, NULL, &count));
            line("    count", count);
            fill(name, 0xcc, sizeof name);
            show("  name", to_name(&found[i], 64, name, &count));
            put("    ");
            put_wide(name);
            put("\r\n");
        } else {
            bytes("    is", &found[i], 16);
        }
    }
    show("guid null", to_guid(NULL, &none));
    widened(name, "png");
    show("guid out null", to_guid(name, NULL));
    for (i = 0; i < 6; i++) {
        count = FILLED;
        fill(name, 0xcc, sizeof name);
        line("room", i);
        show("  name", to_name(&found[1], i, name, &count));
        line("    count", count);
        bytes("    is", name, 12);
        show("  alone", to_name(&found[1], i, name, NULL));
        bytes("    is", name, 12);
        count = FILLED;
        show("  nowhere", to_name(&found[1], i, NULL, &count));
        line("    count", count);
    }
    show("nothing", to_name(&found[1], 0, NULL, NULL));
    show("nothing sized", to_name(&found[1], 8, NULL, NULL));
    for (i = 0; i < sizeof odd / sizeof *odd; i++) {
        line("odd", i);
        fill(&none, 0xcc, 16);
        widened(name, odd[i]);
        show("  guid", to_guid(name, &none));
        bytes("    is", &none, 16);
    }
    fill(&none, 0, 16);
    count = FILLED;
    show("none nowhere", to_name(&none, 0, NULL, &count));
    line("  count", count);
    show("none without room", to_name(&none, 0, name, &count));
    show("name null", to_name(NULL, 8, name, &count));
    fill(name, 0xcc, sizeof name);
    count = FILLED;
    show("name none", to_name(&none, 8, name, &count));
    line("  count", count);
    bytes("  is", name, 12);
    for (k = 0; k < sizeof words / sizeof *words; k++) {
        const char *w = words[k];
        if (!(w[0] == 'x' && w[1] == 'm') && k != 1 && k != 0) {
            continue;
        }
        put("schemas of ");
        put(w);
        put("\r\n");
        for (i = 0; i < sizeof schemas / sizeof *schemas; i++) {
            widened(space, schemas[i]);
            count = FILLED;
            fill(name, 0xcc, sizeof name);
            put("  ");
            put(schemas[i]);
            if (show("", schema(&found[k], space, 64, name, &count)) == 0) {
                put("    ");
                put_wide(name);
                put("\r\n");
            }
            line("    count", count);
        }
    }
    widened(space, schemas[0]);
    for (k = 0; k < sizeof words / sizeof *words; k++) {
        put("first schema of ");
        put(words[k]);
        show("", schema(&found[k], space, 64, name, &count));
    }
    widened(space, "HTTP://ns.adobe.com/xap/1.0/");
    show("upper schema", schema(&found[15], space, 64, name, &count));
    for (k = 0; k < sizeof words / sizeof *words; k++) {
        if (words[k][0] == 'x' && words[k][3] == 0) {
            for (i = 0; i < 6; i++) {
                widened(space, schemas[0]);
                count = FILLED;
                fill(name, 0xcc, sizeof name);
                line("room", i);
                show("  schema", schema(&found[k], space, i, name, &count));
                line("    count", count);
                bytes("    is", name, 12);
                count = FILLED;
                show("  nowhere", schema(&found[k], space, i, NULL, &count));
                line("    count", count);
                show("  alone", schema(&found[k], space, i, name, NULL));
            }
            show("schema null", schema(&found[k], NULL, 64, name, &count));
        }
    }
    widened(space, "nothing");
    show("schema without room", schema(&found[15], space, 0, name, &count));
    show("format null", schema(NULL, space, 64, name, &count));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    module = LoadLibraryA("windowscodecs.dll");
    SetLastError(MARK);
    factories();
    wic = factory();
    names();
    convert();
    RELEASE(wic);
    ExitProcess(42);
}
