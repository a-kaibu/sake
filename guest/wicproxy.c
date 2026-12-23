/*
 * windowscodecs.dll の、COM のメソッドを関数にしたもの (名前の終わりが _Proxy) の測定: 呼ばれたメソッドの番号と引数を書くだけの物を
 * ゲストの中で作って渡し、どのメソッドをどの引数で呼ぶか、答えをそのまま返すか、NULL の物と引数をどう扱うかを書く。
 */
#include "wic.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

/* 関数の名前と、引数の数 (物も)。 */
static const struct {
    const char *name;
    DWORD count;
} proxies[] = {
    {"IPropertyBag2_Write_Proxy", 4},
    {"IWICBitmapClipper_Initialize_Proxy", 3},
    {"IWICBitmapCodecInfo_DoesSupportAnimation_Proxy", 2},
    {"IWICBitmapCodecInfo_DoesSupportLossless_Proxy", 2},
    {"IWICBitmapCodecInfo_DoesSupportMultiframe_Proxy", 2},
    {"IWICBitmapCodecInfo_GetContainerFormat_Proxy", 2},
    {"IWICBitmapCodecInfo_GetDeviceManufacturer_Proxy", 4},
    {"IWICBitmapCodecInfo_GetDeviceModels_Proxy", 4},
    {"IWICBitmapCodecInfo_GetFileExtensions_Proxy", 4},
    {"IWICBitmapCodecInfo_GetMimeTypes_Proxy", 4},
    {"IWICBitmapDecoder_CopyPalette_Proxy", 2},
    {"IWICBitmapDecoder_GetColorContexts_Proxy", 4},
    {"IWICBitmapDecoder_GetDecoderInfo_Proxy", 2},
    {"IWICBitmapDecoder_GetFrameCount_Proxy", 2},
    {"IWICBitmapDecoder_GetFrame_Proxy", 3},
    {"IWICBitmapDecoder_GetMetadataQueryReader_Proxy", 2},
    {"IWICBitmapDecoder_GetPreview_Proxy", 2},
    {"IWICBitmapDecoder_GetThumbnail_Proxy", 2},
    {"IWICBitmapEncoder_Commit_Proxy", 1},
    {"IWICBitmapEncoder_CreateNewFrame_Proxy", 3},
    {"IWICBitmapEncoder_GetEncoderInfo_Proxy", 2},
    {"IWICBitmapEncoder_GetMetadataQueryWriter_Proxy", 2},
    {"IWICBitmapEncoder_Initialize_Proxy", 3},
    {"IWICBitmapEncoder_SetPalette_Proxy", 2},
    {"IWICBitmapEncoder_SetThumbnail_Proxy", 2},
    {"IWICBitmapFlipRotator_Initialize_Proxy", 3},
    {"IWICBitmapFrameDecode_GetColorContexts_Proxy", 4},
    {"IWICBitmapFrameDecode_GetMetadataQueryReader_Proxy", 2},
    {"IWICBitmapFrameDecode_GetThumbnail_Proxy", 2},
    {"IWICBitmapFrameEncode_Commit_Proxy", 1},
    {"IWICBitmapFrameEncode_GetMetadataQueryWriter_Proxy", 2},
    {"IWICBitmapFrameEncode_Initialize_Proxy", 2},
    {"IWICBitmapFrameEncode_SetColorContexts_Proxy", 3},
    {"IWICBitmapFrameEncode_SetResolution_Proxy", 5},
    {"IWICBitmapFrameEncode_SetSize_Proxy", 3},
    {"IWICBitmapFrameEncode_SetThumbnail_Proxy", 2},
    {"IWICBitmapFrameEncode_WriteSource_Proxy", 3},
    {"IWICBitmapLock_GetDataPointer_STA_Proxy", 3},
    {"IWICBitmapLock_GetStride_Proxy", 2},
    {"IWICBitmapScaler_Initialize_Proxy", 5},
    {"IWICBitmapSource_CopyPalette_Proxy", 2},
    {"IWICBitmapSource_CopyPixels_Proxy", 5},
    {"IWICBitmapSource_GetPixelFormat_Proxy", 2},
    {"IWICBitmapSource_GetResolution_Proxy", 3},
    {"IWICBitmapSource_GetSize_Proxy", 3},
    {"IWICBitmap_Lock_Proxy", 4},
    {"IWICBitmap_SetPalette_Proxy", 2},
    {"IWICBitmap_SetResolution_Proxy", 5},
    {"IWICColorContext_InitializeFromMemory_Proxy", 3},
    {"IWICComponentFactory_CreateMetadataWriterFromReader_Proxy", 4},
    {"IWICComponentFactory_CreateQueryWriterFromBlockWriter_Proxy", 3},
    {"IWICComponentInfo_GetAuthor_Proxy", 4},
    {"IWICComponentInfo_GetCLSID_Proxy", 2},
    {"IWICComponentInfo_GetFriendlyName_Proxy", 4},
    {"IWICComponentInfo_GetSpecVersion_Proxy", 4},
    {"IWICComponentInfo_GetVersion_Proxy", 4},
    {"IWICFastMetadataEncoder_Commit_Proxy", 1},
    {"IWICFastMetadataEncoder_GetMetadataQueryWriter_Proxy", 2},
    {"IWICFormatConverter_Initialize_Proxy", 8},
    {"IWICImagingFactory_CreateBitmapClipper_Proxy", 2},
    {"IWICImagingFactory_CreateBitmapFlipRotator_Proxy", 2},
    {"IWICImagingFactory_CreateBitmapFromHBITMAP_Proxy", 5},
    {"IWICImagingFactory_CreateBitmapFromHICON_Proxy", 3},
    {"IWICImagingFactory_CreateBitmapFromMemory_Proxy", 8},
    {"IWICImagingFactory_CreateBitmapFromSource_Proxy", 4},
    {"IWICImagingFactory_CreateBitmapScaler_Proxy", 2},
    {"IWICImagingFactory_CreateBitmap_Proxy", 6},
    {"IWICImagingFactory_CreateComponentInfo_Proxy", 3},
    {"IWICImagingFactory_CreateDecoderFromFileHandle_Proxy", 5},
    {"IWICImagingFactory_CreateDecoderFromFilename_Proxy", 6},
    {"IWICImagingFactory_CreateDecoderFromStream_Proxy", 5},
    {"IWICImagingFactory_CreateEncoder_Proxy", 4},
    {"IWICImagingFactory_CreateFastMetadataEncoderFromDecoder_Proxy", 3},
    {"IWICImagingFactory_CreateFastMetadataEncoderFromFrameDecode_Proxy", 3},
    {"IWICImagingFactory_CreateFormatConverter_Proxy", 2},
    {"IWICImagingFactory_CreatePalette_Proxy", 2},
    {"IWICImagingFactory_CreateQueryWriterFromReader_Proxy", 4},
    {"IWICImagingFactory_CreateQueryWriter_Proxy", 4},
    {"IWICImagingFactory_CreateStream_Proxy", 2},
    {"IWICMetadataBlockReader_GetCount_Proxy", 2},
    {"IWICMetadataBlockReader_GetReaderByIndex_Proxy", 3},
    {"IWICMetadataQueryReader_GetContainerFormat_Proxy", 2},
    {"IWICMetadataQueryReader_GetEnumerator_Proxy", 2},
    {"IWICMetadataQueryReader_GetLocation_Proxy", 4},
    {"IWICMetadataQueryReader_GetMetadataByName_Proxy", 3},
    {"IWICMetadataQueryWriter_RemoveMetadataByName_Proxy", 2},
    {"IWICMetadataQueryWriter_SetMetadataByName_Proxy", 3},
    {"IWICPalette_GetColorCount_Proxy", 2},
    {"IWICPalette_GetColors_Proxy", 4},
    {"IWICPalette_GetType_Proxy", 2},
    {"IWICPalette_HasAlpha_Proxy", 2},
    {"IWICPalette_InitializeCustom_Proxy", 3},
    {"IWICPalette_InitializeFromBitmap_Proxy", 4},
    {"IWICPalette_InitializeFromPalette_Proxy", 2},
    {"IWICPalette_InitializePredefined_Proxy", 3},
    {"IWICPixelFormatInfo_GetBitsPerPixel_Proxy", 2},
    {"IWICPixelFormatInfo_GetChannelCount_Proxy", 2},
    {"IWICPixelFormatInfo_GetChannelMask_Proxy", 5},
    {"IWICStream_InitializeFromIStream_Proxy", 2},
    {"IWICStream_InitializeFromMemory_Proxy", 3}};
#define SLOTS 40

static void *table[SLOTS];
static DWORD room[64], wanted;
/* メソッドの答え。 */
__attribute__((used)) static DWORD answers = 0x87654321u;

/* 渡した引数を、場所の番目か値で書く。 */
static void shown(DWORD value) {
    DWORD from = (DWORD)room, base, limit;
    /* スレッドの情報の、スタックの上の端と下の端。 */
    __asm__("movl %%fs:4, %0\n\tmovl %%fs:8, %1" : "=r"(base), "=r"(limit));
    put(" ");
    if (value >= limit && value < base) {
        /* 関数の自分の場所。 */
        put("local=");
        put_hex(*(const DWORD *)value);
        *(DWORD *)value = 0x55;
        return;
    }
    if (value >= from && value < from + sizeof room) {
        put("room");
        put_hex(value - from);
    } else {
        put_hex(value);
    }
}

static int silent, reached;

/* メソッドが呼ばれた。stack は番号・戻り先・引数。引数の数を返す。 */
__attribute__((used)) static DWORD __cdecl called(const DWORD *stack) {
    DWORD slot = stack[0], count = slot == 0 ? 3 : slot < 3 ? 1 : wanted, i;
    reached = 1;
    if (silent) {
        return count;
    }
    put("    slot=");
    put_hex(slot);
    for (i = 0; i < count; i++) {
        shown(stack[2 + i]);
    }
    if (slot == 0) {
        bytes(" iid", (const void *)stack[3], 16);
    }
    put("\r\n");
    SetLastError(77);
    return count;
}

__attribute__((naked, used)) static void common(void) {
    __asm__("pushl %esp\n\t"
            "calll _called\n\t"
            "addl $4, %esp\n\t"
            "movl 4(%esp), %ecx\n\t"
            "leal 8(%esp,%eax,4), %esp\n\t"
            "pushl %ecx\n\t"
            "movl _answers, %eax\n\t"
            "retl");
}

/* 番号を積んで common へ行く、16 バイトずつのメソッドの並び。 */
__attribute__((naked, used, aligned(16))) static void stubs(void) {
    __asm__(".set slot, 0\n\t"
            ".rept 40\n\t"
            ".balign 16\n\t"
            "pushl $slot\n\t"
            "jmp _common\n\t"
            ".set slot, slot + 1\n\t"
            ".endr");
}

/* 引数 count 個で function を呼ぶ。popped に、関数が捨てた引数のバイト数を書く。 */
__attribute__((naked)) static DWORD __cdecl invoke(void *function, DWORD count, const DWORD *args, DWORD *popped) {
    __asm__("pushl %ebp\n\t"
            "movl %esp, %ebp\n\t"
            "pushl %ebx\n\t"
            "movl 12(%ebp), %ecx\n\t"
            "movl 16(%ebp), %edx\n\t"
            "1: testl %ecx, %ecx\n\t"
            "jz 2f\n\t"
            "pushl -4(%edx,%ecx,4)\n\t"
            "decl %ecx\n\t"
            "jmp 1b\n\t"
            "2: movl %esp, %ebx\n\t"
            "calll *8(%ebp)\n\t"
            "movl %esp, %ecx\n\t"
            "subl %ebx, %ecx\n\t"
            "movl 20(%ebp), %edx\n\t"
            "movl %ecx, (%edx)\n\t"
            "leal -4(%ebp), %esp\n\t"
            "popl %ebx\n\t"
            "popl %ebp\n\t"
            "retl");
}

/* 引数の中身を確かめる関数を、値を変えて呼ぶ。 */
static void special(HANDLE module) {
    /* double の下と上の語: 0、-0、1、-1、最小の正の数、96、無限大、非数。 */
    static const DWORD numbers[][2] = {{0, 0}, {0, 0x80000000u}, {0, 0x3ff00000u}, {0, 0xbff00000u}, {1, 0}, {0, 0x40580000u}, {0, 0x7ff00000u}, {0, 0x7ff80000u}};
    static const int rects[][4] = {{0, 0, 1, 1}, {0, 0, 0, 1}, {0, 0, 1, 0}, {-1, 0, 1, 1}, {0, -1, 1, 1}, {0, 0, -1, 1}, {0, 0, 1, -1}, {5, 6, 7, 8},
        {-1, 0, 0, 1}, {0, -1, 1, 0}, {-1, 0, -1, 1}, {0, -1, 1, -1}, {-1, -1, -1, -1}, {0, 0, 0, 0}, {-0x7fffffff - 1, 0, 1, 1}, {0x7fffffff, 0, 0x7fffffff, 1}};
    void *function = GetProcAddress(module, "IWICBitmapFrameEncode_SetResolution_Proxy");
    DWORD args[8], popped, i, k;
    put("resolution\r\n");
    for (i = 0; i < 8; i++) {
        for (k = 0; k < 8; k++) {
            room[0] = (DWORD)table;
            args[0] = (DWORD)room;
            args[1] = numbers[i][0];
            args[2] = numbers[i][1];
            args[3] = numbers[k][0];
            args[4] = numbers[k][1];
            wanted = 5;
            line("  across", i);
            line("  down", k);
            line("    answer", invoke(function, 5, args, &popped));
        }
    }
    /* 通る最小の数を、上の語と下の語の順に二分で探す。 */
    {
        DWORD high = 0, low = 0, bit;
        silent = 1;
        for (bit = 0x40000000u; bit != 0; bit >>= 1) {
            args[2] = args[4] = high | bit;
            args[1] = args[3] = 0;
            reached = 0;
            invoke(function, 5, args, &popped);
            if (!reached) {
                high |= bit;
            }
        }
        for (bit = 0x80000000u; bit != 0; bit >>= 1) {
            args[2] = args[4] = high;
            args[1] = args[3] = low | bit;
            reached = 0;
            invoke(function, 5, args, &popped);
            if (!reached) {
                low |= bit;
            }
        }
        silent = 0;
        line("  refused high", high);
        line("  refused low", low);
    }
    put("source\r\n");
    function = GetProcAddress(module, "IWICBitmapFrameEncode_WriteSource_Proxy");
    for (i = 0; i < 16; i++) {
        args[0] = (DWORD)room;
        args[1] = (DWORD)&room[4];
        args[2] = (DWORD)&room[8];
        for (k = 0; k < 4; k++) {
            room[8 + k] = (DWORD)rects[i][k];
        }
        wanted = 3;
        line("  rect", i);
        line("    answer", invoke(function, 3, args, &popped));
    }
    put("size\r\n");
    function = GetProcAddress(module, "IWICBitmapFrameEncode_SetSize_Proxy");
    for (i = 0; i < 4; i++) {
        args[1] = i == 0 ? 0x7fffffffu : i == 1 ? 0x80000000u : 1;
        args[2] = i == 2 ? 0x7fffffffu : i == 3 ? 0x80000000u : 1;
        line("  size", i);
        line("    answer", invoke(function, 3, args, &popped));
    }
    put("contexts\r\n");
    function = GetProcAddress(module, "IWICBitmapFrameEncode_SetColorContexts_Proxy");
    args[1] = 0;
    args[2] = 0;
    line("  nothing", invoke(function, 3, args, &popped));
    put("count\r\n");
    function = GetProcAddress(module, "IWICPalette_GetColorCount_Proxy");
    for (i = 0; i < 3; i++) {
        answers = i == 0 ? 0 : i == 1 ? 1 : 0x80004005u;
        room[4] = FILLED;
        args[1] = (DWORD)&room[4];
        wanted = 2;
        line("  hr", answers);
        line("    answer", invoke(function, 2, args, &popped));
        line("    count", room[4]);
    }
}

void entry(void) {
    HANDLE module;
    DWORD i, k, n;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    CoInitialize(NULL);
    for (i = 0; i < SLOTS; i++) {
        table[i] = (char *)stubs + 16 * i;
    }
    module = LoadLibraryA("windowscodecs.dll");
    line("module", module != NULL);
    for (i = 0; i < sizeof proxies / sizeof *proxies; i++) {
        void *function = GetProcAddress(module, proxies[i].name);
        put(proxies[i].name);
        put("\r\n");
        if (function == NULL) {
            put("  none\r\n");
            continue;
        }
        wanted = proxies[i].count;
        /* k が 0 なら全ての引数を場所の番地にし、他は k - 1 番目の引数を 0 にする。 */
        for (k = 0; k <= wanted; k++) {
            DWORD args[8], popped = FILLED, answer;
            for (n = 0; n < 8; n++) {
                args[n] = (DWORD)&room[n * 4];
            }
            args[0] = (DWORD)room;
            if (k != 0) {
                args[k - 1] = 0;
            }
            for (n = 0; n < 64; n++) {
                room[n] = FILLED;
            }
            room[0] = (DWORD)table;
            put("  zero=");
            put_hex(k);
            put("\r\n");
            SetLastError(MARK);
            answer = invoke(function, wanted, args, &popped);
            put("    answer=");
            put_hex(answer);
            put(" popped=");
            put_hex(popped);
            put(" error=");
            put_hex(GetLastError());
            put("\r\n");
            for (n = 1; n < 64; n++) {
                if (room[n] != FILLED) {
                    put("    wrote");
                    put_hex(n * 4);
                    put("=");
                    put_hex(room[n]);
                    put("\r\n");
                }
            }
        }
    }
    special(module);
    ExitProcess(42);
}
