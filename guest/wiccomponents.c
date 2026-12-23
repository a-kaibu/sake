/*
 * WIC に登録された部品の表 (IWICImagingFactory::CreateComponentEnumerator) の、部品の種類・CLSID と、入れ物かメタデータの形式の GUID と
 * その短い名前の測定。CreateComponentInfo が答える GUID と、WICMapGuidToShortName が知る GUID の全てを決めるために使う。
 */
#include "wicfile.h"

typedef unsigned short WCHAR;

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef HRESULT(WINAPI *TO_NAME)(const GUID *, DWORD, WCHAR *, DWORD *);

static TO_NAME to_name;

/* 部品の、入れ物かメタデータの形式とその名前。 */
static void format_of(void *info) {
    static const GUID faces[] = {{0xe87a44c4, 0xb76e, 0x4c47, {0x8b, 0x09, 0x29, 0x8e, 0xb1, 0x2a, 0x27, 0x14}},
        {0xaba958bf, 0xc672, 0x44d1, {0x8d, 0x61, 0xce, 0x6d, 0xf2, 0xe6, 0x82, 0xc2}}};
    DWORD i, k;
    for (i = 0; i < 2; i++) {
        void *face = NULL;
        GUID guid;
        WCHAR name[64];
        HRESULT hr;
        if (QUERY(info, &faces[i], &face) != 0) {
            continue;
        }
        hr = CALL1(face, 11, &guid);
        line("    kind", i);
        line("      format", (DWORD)hr);
        bytes("      guid", &guid, 16);
        hr = to_name(&guid, 64, name, NULL);
        line("      name", (DWORD)hr);
        if (hr == 0) {
            put("      ");
            for (k = 0; name[k] != 0; k++) {
                char one[2] = {(char)name[k], 0};
                put(one);
            }
            put("\r\n");
        }
        RELEASE(face);
    }
}

#define NEW_ENUMERATOR 23

typedef HRESULT(WINAPI *SCHEMA)(const GUID *, WCHAR *, DWORD, WCHAR *, DWORD *);

/* DLL の中にある名前空間の文字列 (http:// か adobe: で始まる UTF-16) の全てと、WICMapSchemaToName の答え。 */
static void schemas(const unsigned char *base) {
    static const GUID xmp = {0xbb5acc38, 0xf216, 0x4cec, {0xa6, 0xc5, 0x5f, 0x6e, 0x73, 0x97, 0x63, 0xa9}};
    SCHEMA schema = (SCHEMA)GetProcAddress((HANDLE)base, "WICMapSchemaToName");
    DWORD size = *(const DWORD *)(base + *(const DWORD *)(base + 0x3c) + 0x50), at, k;
    for (at = 0; at + 16 < size; at += 2) {
        const WCHAR *text = (const WCHAR *)(base + at);
        WCHAR name[64];
        HRESULT hr;
        if (!(text[0] == 'h' && text[1] == 't' && text[2] == 't' && text[3] == 'p' && text[4] == ':') && !(text[0] == 'a' && text[1] == 'd' && text[2] == 'o' && text[3] == 'b' && text[4] == 'e' && text[5] == ':')) {
            continue;
        }
        put("schema ");
        for (k = 0; text[k] != 0 && k < 200; k++) {
            char one[2] = {(char)text[k], 0};
            put(one);
        }
        put("\r\n");
        hr = schema(&xmp, (WCHAR *)text, 64, name, &k);
        line("  name", (DWORD)hr);
        if (hr == 0) {
            put("  ");
            for (k = 0; name[k] != 0; k++) {
                char one[2] = {(char)name[k], 0};
                put(one);
            }
            put("\r\n");
        }
    }
}

void entry(void) {
    static const GUID IID_INFO = {0x23bc3f0a, 0x698b, 0x4357, {0x88, 0x6b, 0xf2, 0x4d, 0x50, 0x67, 0x13, 0x34}};
    DWORD bit, option;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    to_name = (TO_NAME)GetProcAddress(LoadLibraryA("windowscodecs.dll"), "WICMapGuidToShortName");
    for (bit = 0; bit < 8; bit++) {
        for (option = 0; option < 2; option++) {
            void *names = NULL, *one = NULL;
            line("types", 1u << bit);
            line("  options", option == 0 ? 0 : 0x80000000u);
            if (show("  enumerator", CALL3(wic, NEW_ENUMERATOR, 1u << bit, option == 0 ? 0 : 0x80000000u, &names)) != 0) {
                continue;
            }
            while (CALL3(names, 3, 1, &one, NULL) == 0) {
                void *info = NULL, *again = NULL;
                GUID guid;
                QUERY(one, &IID_INFO, &info);
                CALL1(info, 4, &guid);
                bytes("  clsid", &guid, 16);
                line("    info", CALL2(wic, NEW_COMPONENT_INFO, &guid, &again));
                line("    same", again == info);
                if (option == 0) {
                    format_of(info);
                }
                if (again != NULL) {
                    RELEASE(again);
                }
                RELEASE(info);
                RELEASE(one);
                one = NULL;
            }
            RELEASE(names);
        }
    }
    schemas((const unsigned char *)LoadLibraryA("windowscodecs.dll"));
    RELEASE(wic);
    ExitProcess(42);
}
