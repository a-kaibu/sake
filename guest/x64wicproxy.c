/*
 * x64 の windowscodecs.dll の、COM のメソッドを関数にしたもの (名前の終わりが _Proxy) の測定。guest/wicproxy.c の x64 版で、
 * 呼ばれたメソッドの番号と引数を書くだけの物を作って渡す。引数は全て 8 バイトのレジスターと積み場で渡る。
 * 引数に double がある IWICBitmapFrameEncode_SetResolution_Proxy・IWICBitmap_SetResolution_Proxy は XMM レジスターで、IWICFormatConverter_Initialize_Proxy の
 * しきい値は積み場で渡る。double は 8 バイトのビット列で書く。
 */
#include "row.h"

int _fltused = 0;

typedef unsigned long long U64;
typedef long HRESULT;

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

#define FILLED 0xCCCCCCCCu

#define SLOTS 40

static DWORD room[128], wanted;
/* メソッドの答え。 */
static DWORD answers = 0x87654321u;

static void say(const char *name, DWORD value) {
    add_text(name);
    add('=');
    add_number(value);
    finish();
}

/* 渡した引数を、場所の番目か値で書く。 */
static void shown(U64 value) {
    U64 from = (U64)room, base, limit;
    /* スレッドの情報の、スタックの上の端と下の端。 */
    __asm__("movq %%gs:8, %0\n\tmovq %%gs:16, %1" : "=r"(base), "=r"(limit));
    add(' ');
    if (value >= limit && value < base) {
        /* 関数の自分の場所。 */
        add_text("local=");
        add_number(*(const DWORD *)value);
        *(DWORD *)value = 0x55;
        return;
    }
    /* 32 ビットの引数 (列挙など) は、実機の関数が上の半分を決めずに渡すので、下の半分で比べる。 */
    if ((DWORD)value - (DWORD)from < sizeof room) {
        add_text("room");
        add_number((DWORD)value - (DWORD)from);
    } else {
        add_number((DWORD)value);
    }
}

static void called(DWORD slot, const U64 *args) {
    DWORD count = slot == 0 ? 3 : slot < 3 ? 1 : wanted, i;
    add_text("    slot=");
    add_number(slot);
    for (i = 0; i < count; i++) {
        shown(args[i]);
    }
    finish();
    SetLastError(77);
}

#define STUB(n)                                                                                                   \
    static HRESULT WINAPI stub##n(U64 a, U64 b, U64 c, U64 d, U64 e, U64 f, U64 g, U64 h) {                       \
        U64 args[8] = {a, b, c, d, e, f, g, h};                                                                    \
        called(n, args);                                                                                           \
        return (HRESULT)answers;                                                                                   \
    }
#define EACH(X) X(0) X(1) X(2) X(3) X(4) X(5) X(6) X(7) X(8) X(9) X(10) X(11) X(12) X(13) X(14) X(15) X(16) X(17) X(18) X(19) X(20) X(21) X(22) X(23) X(24) X(25) X(26) X(27) X(28) X(29) X(30) X(31) X(32) X(33) X(34) X(35) X(36) X(37) X(38) X(39)
EACH(STUB)
#define ENTRY(n) (void *)stub##n,
static void *table[SLOTS] = {EACH(ENTRY)};

typedef HRESULT(WINAPI *Proxy)(U64, U64, U64, U64, U64, U64, U64, U64);

static HRESULT invoke(void *function, const U64 *args) {
    return ((Proxy)function)(args[0], args[1], args[2], args[3], args[4], args[5], args[6], args[7]);
}

static void *found(HANDLE module, const char *name) {
    return GetProcAddress(module, name);
}

/* 引数の中身を確かめる関数を、値を変えて呼ぶ。 */
static void special(HANDLE module) {
    static const int rects[][4] = {{0, 0, 1, 1}, {0, 0, 0, 1}, {0, 0, 1, 0}, {-1, 0, 1, 1}, {0, -1, 1, 1}, {0, 0, -1, 1}, {0, 0, 1, -1}, {5, 6, 7, 8},
        {-1, 0, 0, 1}, {0, -1, 1, 0}, {-1, -1, -1, -1}, {0, 0, 0, 0}, {-0x7fffffff - 1, 0, 1, 1}, {0x7fffffff, 0, 0x7fffffff, 1}};
    void *function = GetProcAddress(module, "IWICBitmapFrameEncode_WriteSource_Proxy");
    U64 args[8] = {0};
    DWORD i, k;
    put("source\r\n");
    for (i = 0; i < sizeof rects / sizeof *rects; i++) {
        args[0] = (U64)room;
        args[1] = (U64)&room[4];
        args[2] = (U64)&room[8];
        for (k = 0; k < 4; k++) {
            room[8 + k] = (DWORD)rects[i][k];
        }
        wanted = 3;
        say("  rect", i);
        say("    answer", (DWORD)invoke(function, args));
    }
    put("size\r\n");
    function = GetProcAddress(module, "IWICBitmapFrameEncode_SetSize_Proxy");
    for (i = 0; i < 4; i++) {
        args[0] = (U64)room;
        args[1] = i == 0 ? 0x7fffffffu : i == 1 ? 0x80000000u : 1;
        args[2] = i == 2 ? 0x7fffffffu : i == 3 ? 0x80000000u : 1;
        say("  size", i);
        say("    answer", (DWORD)invoke(function, args));
    }
    put("contexts\r\n");
    function = GetProcAddress(module, "IWICBitmapFrameEncode_SetColorContexts_Proxy");
    args[1] = 0;
    args[2] = 0;
    say("  nothing", (DWORD)invoke(function, args));
    put("count\r\n");
    function = GetProcAddress(module, "IWICPalette_GetColorCount_Proxy");
    for (i = 0; i < 3; i++) {
        answers = i == 0 ? 0 : i == 1 ? 1 : 0x80004005u;
        room[4] = FILLED;
        args[1] = (U64)&room[4];
        wanted = 2;
        say("  hr", answers);
        say("    answer", (DWORD)invoke(function, args));
        say("    count", room[4]);
    }
}

static void bits(double value) {
    union {
        double number;
        U64 whole;
    } both;
    both.number = value;
    add(' ');
    add_number((DWORD)(both.whole >> 32));
    add(' ');
    add_number((DWORD)both.whole);
}

static HRESULT WINAPI resolution_called(void *object, double x, double y) {
    add_text("    resolution this=");
    add_number(object == (void *)room);
    bits(x);
    bits(y);
    finish();
    SetLastError(77);
    return (HRESULT)answers;
}

static HRESULT WINAPI initialize_called(void *object, void *source, void *format, U64 dither, void *palette, double threshold, U64 type) {
    add_text("    initialize this=");
    add_number(object == (void *)room);
    add(' ');
    add_number(source == (void *)&room[4]);
    add(' ');
    add_number(format == (void *)&room[8]);
    add(' ');
    add_number((DWORD)dither);
    add(' ');
    add_number(palette == (void *)&room[12]);
    bits(threshold);
    add(' ');
    add_number((DWORD)type);
    finish();
    SetLastError(77);
    return (HRESULT)answers;
}

typedef HRESULT(WINAPI *Resolution)(void *, double, double);
typedef HRESULT(WINAPI *Initialize)(void *, void *, void *, U64, void *, double, U64);

/* 引数に double がある関数。 */
static void doubles(HANDLE module) {
    static const double values[][2] = {{96, 96}, {72.5, 300}, {0, 96}, {96, 0}, {-1, 96}, {96, -1}, {1e-20, 96}};
    static void *mine[SLOTS];
    Resolution frame = (Resolution)found(module, "IWICBitmapFrameEncode_SetResolution_Proxy");
    Resolution bitmap = (Resolution)found(module, "IWICBitmap_SetResolution_Proxy");
    Initialize converter = (Initialize)found(module, "IWICFormatConverter_Initialize_Proxy");
    DWORD i, k;
    for (i = 0; i < SLOTS; i++) {
        mine[i] = table[i];
    }
    /* IWICBitmapFrameEncode::SetResolution は 5 番目、IWICBitmap::SetResolution は 10 番目、IWICFormatConverter::Initialize は 8 番目。 */
    mine[5] = (void *)resolution_called;
    mine[10] = (void *)resolution_called;
    mine[8] = (void *)initialize_called;
    *(void ***)room = mine;
    answers = 0;
    for (k = 0; k < 2; k++) {
        put(k == 0 ? "frame resolution\r\n" : "bitmap resolution\r\n");
        for (i = 0; i < sizeof values / sizeof *values; i++) {
            SetLastError(MARK);
            say("  answer", (DWORD)(k == 0 ? frame : bitmap)(room, values[i][0], values[i][1]));
            say("  error", GetLastError());
        }
        SetLastError(MARK);
        say("  null", (DWORD)(k == 0 ? frame : bitmap)(NULL, 96, 96));
    }
    put("initialize\r\n");
    say("  answer", (DWORD)converter(room, &room[4], &room[8], 1, &room[12], 12.5, 2));
    say("  null", (DWORD)converter(NULL, &room[4], &room[8], 1, &room[12], 12.5, 2));
}

/* 引数の NULL を一つずつ変えて呼び、答えと最後のエラーと書かれた所を書く。 */
static void measure(void *function, const char *name, DWORD count) {
    DWORD k, n;
    put(name);
    put("\r\n");
    if (function == NULL) {
        put("  none\r\n");
        return;
    }
    wanted = count;
    /* k が 0 なら全ての引数を場所の番地にし、他は k - 1 番目の引数を 0 にする。 */
    for (k = 0; k <= wanted; k++) {
        U64 args[8];
        DWORD answer;
        for (n = 0; n < 8; n++) {
            args[n] = (U64)&room[n * 4];
        }
        args[0] = (U64)room;
        if (k != 0) {
            args[k - 1] = 0;
        }
        for (n = 0; n < 128; n++) {
            room[n] = FILLED;
        }
        *(void ***)room = table;
        say("  zero", k);
        SetLastError(MARK);
        answer = (DWORD)invoke(function, args);
        add_text("    answer=");
        add_number(answer);
        add_text(" error=");
        add_number(GetLastError());
        finish();
        for (n = 2; n < 128; n++) {
            if (room[n] != FILLED) {
                add_text("    wrote");
                add_number(n * 4);
                add('=');
                add_number(room[n]);
                finish();
            }
        }
    }
}

void entry(void) {
    HANDLE module;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("x64wicproxy: start\r\n");
    module = LoadLibraryA("windowscodecs.dll");
    say("module", module != NULL);
    measure(found(module, "IPropertyBag2_Write_Proxy"), "IPropertyBag2_Write_Proxy", 4);
    measure(found(module, "IWICBitmapClipper_Initialize_Proxy"), "IWICBitmapClipper_Initialize_Proxy", 3);
    measure(found(module, "IWICBitmapCodecInfo_DoesSupportAnimation_Proxy"), "IWICBitmapCodecInfo_DoesSupportAnimation_Proxy", 2);
    measure(found(module, "IWICBitmapCodecInfo_DoesSupportLossless_Proxy"), "IWICBitmapCodecInfo_DoesSupportLossless_Proxy", 2);
    measure(found(module, "IWICBitmapCodecInfo_DoesSupportMultiframe_Proxy"), "IWICBitmapCodecInfo_DoesSupportMultiframe_Proxy", 2);
    measure(found(module, "IWICBitmapCodecInfo_GetContainerFormat_Proxy"), "IWICBitmapCodecInfo_GetContainerFormat_Proxy", 2);
    measure(found(module, "IWICBitmapCodecInfo_GetDeviceManufacturer_Proxy"), "IWICBitmapCodecInfo_GetDeviceManufacturer_Proxy", 4);
    measure(found(module, "IWICBitmapCodecInfo_GetDeviceModels_Proxy"), "IWICBitmapCodecInfo_GetDeviceModels_Proxy", 4);
    measure(found(module, "IWICBitmapCodecInfo_GetFileExtensions_Proxy"), "IWICBitmapCodecInfo_GetFileExtensions_Proxy", 4);
    measure(found(module, "IWICBitmapCodecInfo_GetMimeTypes_Proxy"), "IWICBitmapCodecInfo_GetMimeTypes_Proxy", 4);
    measure(found(module, "IWICBitmapDecoder_CopyPalette_Proxy"), "IWICBitmapDecoder_CopyPalette_Proxy", 2);
    measure(found(module, "IWICBitmapDecoder_GetColorContexts_Proxy"), "IWICBitmapDecoder_GetColorContexts_Proxy", 4);
    measure(found(module, "IWICBitmapDecoder_GetDecoderInfo_Proxy"), "IWICBitmapDecoder_GetDecoderInfo_Proxy", 2);
    measure(found(module, "IWICBitmapDecoder_GetFrameCount_Proxy"), "IWICBitmapDecoder_GetFrameCount_Proxy", 2);
    measure(found(module, "IWICBitmapDecoder_GetFrame_Proxy"), "IWICBitmapDecoder_GetFrame_Proxy", 3);
    measure(found(module, "IWICBitmapDecoder_GetMetadataQueryReader_Proxy"), "IWICBitmapDecoder_GetMetadataQueryReader_Proxy", 2);
    measure(found(module, "IWICBitmapDecoder_GetPreview_Proxy"), "IWICBitmapDecoder_GetPreview_Proxy", 2);
    measure(found(module, "IWICBitmapDecoder_GetThumbnail_Proxy"), "IWICBitmapDecoder_GetThumbnail_Proxy", 2);
    measure(found(module, "IWICBitmapEncoder_Commit_Proxy"), "IWICBitmapEncoder_Commit_Proxy", 1);
    measure(found(module, "IWICBitmapEncoder_CreateNewFrame_Proxy"), "IWICBitmapEncoder_CreateNewFrame_Proxy", 3);
    measure(found(module, "IWICBitmapEncoder_GetEncoderInfo_Proxy"), "IWICBitmapEncoder_GetEncoderInfo_Proxy", 2);
    measure(found(module, "IWICBitmapEncoder_GetMetadataQueryWriter_Proxy"), "IWICBitmapEncoder_GetMetadataQueryWriter_Proxy", 2);
    measure(found(module, "IWICBitmapEncoder_Initialize_Proxy"), "IWICBitmapEncoder_Initialize_Proxy", 3);
    measure(found(module, "IWICBitmapEncoder_SetPalette_Proxy"), "IWICBitmapEncoder_SetPalette_Proxy", 2);
    measure(found(module, "IWICBitmapEncoder_SetThumbnail_Proxy"), "IWICBitmapEncoder_SetThumbnail_Proxy", 2);
    measure(found(module, "IWICBitmapFlipRotator_Initialize_Proxy"), "IWICBitmapFlipRotator_Initialize_Proxy", 3);
    measure(found(module, "IWICBitmapFrameDecode_GetColorContexts_Proxy"), "IWICBitmapFrameDecode_GetColorContexts_Proxy", 4);
    measure(found(module, "IWICBitmapFrameDecode_GetMetadataQueryReader_Proxy"), "IWICBitmapFrameDecode_GetMetadataQueryReader_Proxy", 2);
    measure(found(module, "IWICBitmapFrameDecode_GetThumbnail_Proxy"), "IWICBitmapFrameDecode_GetThumbnail_Proxy", 2);
    measure(found(module, "IWICBitmapFrameEncode_Commit_Proxy"), "IWICBitmapFrameEncode_Commit_Proxy", 1);
    measure(found(module, "IWICBitmapFrameEncode_GetMetadataQueryWriter_Proxy"), "IWICBitmapFrameEncode_GetMetadataQueryWriter_Proxy", 2);
    measure(found(module, "IWICBitmapFrameEncode_Initialize_Proxy"), "IWICBitmapFrameEncode_Initialize_Proxy", 2);
    measure(found(module, "IWICBitmapFrameEncode_SetColorContexts_Proxy"), "IWICBitmapFrameEncode_SetColorContexts_Proxy", 3);
    measure(found(module, "IWICBitmapFrameEncode_SetSize_Proxy"), "IWICBitmapFrameEncode_SetSize_Proxy", 3);
    measure(found(module, "IWICBitmapFrameEncode_SetThumbnail_Proxy"), "IWICBitmapFrameEncode_SetThumbnail_Proxy", 2);
    measure(found(module, "IWICBitmapFrameEncode_WriteSource_Proxy"), "IWICBitmapFrameEncode_WriteSource_Proxy", 3);
    measure(found(module, "IWICBitmapLock_GetDataPointer_STA_Proxy"), "IWICBitmapLock_GetDataPointer_STA_Proxy", 3);
    measure(found(module, "IWICBitmapLock_GetStride_Proxy"), "IWICBitmapLock_GetStride_Proxy", 2);
    measure(found(module, "IWICBitmapScaler_Initialize_Proxy"), "IWICBitmapScaler_Initialize_Proxy", 5);
    measure(found(module, "IWICBitmapSource_CopyPalette_Proxy"), "IWICBitmapSource_CopyPalette_Proxy", 2);
    measure(found(module, "IWICBitmapSource_CopyPixels_Proxy"), "IWICBitmapSource_CopyPixels_Proxy", 5);
    measure(found(module, "IWICBitmapSource_GetPixelFormat_Proxy"), "IWICBitmapSource_GetPixelFormat_Proxy", 2);
    measure(found(module, "IWICBitmapSource_GetResolution_Proxy"), "IWICBitmapSource_GetResolution_Proxy", 3);
    measure(found(module, "IWICBitmapSource_GetSize_Proxy"), "IWICBitmapSource_GetSize_Proxy", 3);
    measure(found(module, "IWICBitmap_Lock_Proxy"), "IWICBitmap_Lock_Proxy", 4);
    measure(found(module, "IWICBitmap_SetPalette_Proxy"), "IWICBitmap_SetPalette_Proxy", 2);
    measure(found(module, "IWICColorContext_InitializeFromMemory_Proxy"), "IWICColorContext_InitializeFromMemory_Proxy", 3);
    measure(found(module, "IWICComponentFactory_CreateMetadataWriterFromReader_Proxy"), "IWICComponentFactory_CreateMetadataWriterFromReader_Proxy", 4);
    measure(found(module, "IWICComponentFactory_CreateQueryWriterFromBlockWriter_Proxy"), "IWICComponentFactory_CreateQueryWriterFromBlockWriter_Proxy", 3);
    measure(found(module, "IWICComponentInfo_GetAuthor_Proxy"), "IWICComponentInfo_GetAuthor_Proxy", 4);
    measure(found(module, "IWICComponentInfo_GetCLSID_Proxy"), "IWICComponentInfo_GetCLSID_Proxy", 2);
    measure(found(module, "IWICComponentInfo_GetFriendlyName_Proxy"), "IWICComponentInfo_GetFriendlyName_Proxy", 4);
    measure(found(module, "IWICComponentInfo_GetSpecVersion_Proxy"), "IWICComponentInfo_GetSpecVersion_Proxy", 4);
    measure(found(module, "IWICComponentInfo_GetVersion_Proxy"), "IWICComponentInfo_GetVersion_Proxy", 4);
    measure(found(module, "IWICFastMetadataEncoder_Commit_Proxy"), "IWICFastMetadataEncoder_Commit_Proxy", 1);
    measure(found(module, "IWICFastMetadataEncoder_GetMetadataQueryWriter_Proxy"), "IWICFastMetadataEncoder_GetMetadataQueryWriter_Proxy", 2);
    measure(found(module, "IWICImagingFactory_CreateBitmapClipper_Proxy"), "IWICImagingFactory_CreateBitmapClipper_Proxy", 2);
    measure(found(module, "IWICImagingFactory_CreateBitmapFlipRotator_Proxy"), "IWICImagingFactory_CreateBitmapFlipRotator_Proxy", 2);
    measure(found(module, "IWICImagingFactory_CreateBitmapFromHBITMAP_Proxy"), "IWICImagingFactory_CreateBitmapFromHBITMAP_Proxy", 5);
    measure(found(module, "IWICImagingFactory_CreateBitmapFromHICON_Proxy"), "IWICImagingFactory_CreateBitmapFromHICON_Proxy", 3);
    measure(found(module, "IWICImagingFactory_CreateBitmapFromMemory_Proxy"), "IWICImagingFactory_CreateBitmapFromMemory_Proxy", 8);
    measure(found(module, "IWICImagingFactory_CreateBitmapFromSource_Proxy"), "IWICImagingFactory_CreateBitmapFromSource_Proxy", 4);
    measure(found(module, "IWICImagingFactory_CreateBitmapScaler_Proxy"), "IWICImagingFactory_CreateBitmapScaler_Proxy", 2);
    measure(found(module, "IWICImagingFactory_CreateBitmap_Proxy"), "IWICImagingFactory_CreateBitmap_Proxy", 6);
    measure(found(module, "IWICImagingFactory_CreateComponentInfo_Proxy"), "IWICImagingFactory_CreateComponentInfo_Proxy", 3);
    measure(found(module, "IWICImagingFactory_CreateDecoderFromFileHandle_Proxy"), "IWICImagingFactory_CreateDecoderFromFileHandle_Proxy", 5);
    measure(found(module, "IWICImagingFactory_CreateDecoderFromFilename_Proxy"), "IWICImagingFactory_CreateDecoderFromFilename_Proxy", 6);
    measure(found(module, "IWICImagingFactory_CreateDecoderFromStream_Proxy"), "IWICImagingFactory_CreateDecoderFromStream_Proxy", 5);
    measure(found(module, "IWICImagingFactory_CreateEncoder_Proxy"), "IWICImagingFactory_CreateEncoder_Proxy", 4);
    measure(found(module, "IWICImagingFactory_CreateFastMetadataEncoderFromDecoder_Proxy"), "IWICImagingFactory_CreateFastMetadataEncoderFromDecoder_Proxy", 3);
    measure(found(module, "IWICImagingFactory_CreateFastMetadataEncoderFromFrameDecode_Proxy"), "IWICImagingFactory_CreateFastMetadataEncoderFromFrameDecode_Proxy", 3);
    measure(found(module, "IWICImagingFactory_CreateFormatConverter_Proxy"), "IWICImagingFactory_CreateFormatConverter_Proxy", 2);
    measure(found(module, "IWICImagingFactory_CreatePalette_Proxy"), "IWICImagingFactory_CreatePalette_Proxy", 2);
    measure(found(module, "IWICImagingFactory_CreateQueryWriterFromReader_Proxy"), "IWICImagingFactory_CreateQueryWriterFromReader_Proxy", 4);
    measure(found(module, "IWICImagingFactory_CreateQueryWriter_Proxy"), "IWICImagingFactory_CreateQueryWriter_Proxy", 4);
    measure(found(module, "IWICImagingFactory_CreateStream_Proxy"), "IWICImagingFactory_CreateStream_Proxy", 2);
    measure(found(module, "IWICMetadataBlockReader_GetCount_Proxy"), "IWICMetadataBlockReader_GetCount_Proxy", 2);
    measure(found(module, "IWICMetadataBlockReader_GetReaderByIndex_Proxy"), "IWICMetadataBlockReader_GetReaderByIndex_Proxy", 3);
    measure(found(module, "IWICMetadataQueryReader_GetContainerFormat_Proxy"), "IWICMetadataQueryReader_GetContainerFormat_Proxy", 2);
    measure(found(module, "IWICMetadataQueryReader_GetEnumerator_Proxy"), "IWICMetadataQueryReader_GetEnumerator_Proxy", 2);
    measure(found(module, "IWICMetadataQueryReader_GetLocation_Proxy"), "IWICMetadataQueryReader_GetLocation_Proxy", 4);
    measure(found(module, "IWICMetadataQueryReader_GetMetadataByName_Proxy"), "IWICMetadataQueryReader_GetMetadataByName_Proxy", 3);
    measure(found(module, "IWICMetadataQueryWriter_RemoveMetadataByName_Proxy"), "IWICMetadataQueryWriter_RemoveMetadataByName_Proxy", 2);
    measure(found(module, "IWICMetadataQueryWriter_SetMetadataByName_Proxy"), "IWICMetadataQueryWriter_SetMetadataByName_Proxy", 3);
    measure(found(module, "IWICPalette_GetColorCount_Proxy"), "IWICPalette_GetColorCount_Proxy", 2);
    measure(found(module, "IWICPalette_GetColors_Proxy"), "IWICPalette_GetColors_Proxy", 4);
    measure(found(module, "IWICPalette_GetType_Proxy"), "IWICPalette_GetType_Proxy", 2);
    measure(found(module, "IWICPalette_HasAlpha_Proxy"), "IWICPalette_HasAlpha_Proxy", 2);
    measure(found(module, "IWICPalette_InitializeCustom_Proxy"), "IWICPalette_InitializeCustom_Proxy", 3);
    measure(found(module, "IWICPalette_InitializeFromBitmap_Proxy"), "IWICPalette_InitializeFromBitmap_Proxy", 4);
    measure(found(module, "IWICPalette_InitializeFromPalette_Proxy"), "IWICPalette_InitializeFromPalette_Proxy", 2);
    measure(found(module, "IWICPalette_InitializePredefined_Proxy"), "IWICPalette_InitializePredefined_Proxy", 3);
    measure(found(module, "IWICPixelFormatInfo_GetBitsPerPixel_Proxy"), "IWICPixelFormatInfo_GetBitsPerPixel_Proxy", 2);
    measure(found(module, "IWICPixelFormatInfo_GetChannelCount_Proxy"), "IWICPixelFormatInfo_GetChannelCount_Proxy", 2);
    measure(found(module, "IWICPixelFormatInfo_GetChannelMask_Proxy"), "IWICPixelFormatInfo_GetChannelMask_Proxy", 5);
    measure(found(module, "IWICStream_InitializeFromIStream_Proxy"), "IWICStream_InitializeFromIStream_Proxy", 2);
    measure(found(module, "IWICStream_InitializeFromMemory_Proxy"), "IWICStream_InitializeFromMemory_Proxy", 3);
    special(module);
    doubles(module);
    put("x64wicproxy: end\r\n");
    ExitProcess(42);
}
