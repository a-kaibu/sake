/*
 * WIC の工場を作って絵を扱った後に読み込まれている DLL を測るゲストの本体 (guest/wicmods.c・guest/wicdeeds.c。測り方は guest/madeset.h)。
 *
 * 読み込む側は、工場を作る関数 made_factory と、放した後の片付け finish、工場だけの行の名前 FACTORIES とその数 FIRST_ACT、放した後も書くか RELEASES、終わりの行 ENDING を決めて
 * から読み込む。工場だけの行の後は、その工場で guest/wicfiles.h の絵などを扱い、作った物を全て放す。
 * - cmyk は CMYK への変換、cmyk-asked・cmyk-back・cmyk-same は CMYK への変換・CMYK からの変換・CMYK 同士の変換ができるかを尋ねるだけ (CanConvert)、scaler は大きさの変換、filename は名前からの読み込み。
 * - gif-decoder・gif-frame・gif-pixels は GIF をデコーダー・絵・画素まで読む。
 * - slash は PNG の絵の覚え書きに "/" で始まらない名前を尋ね、block は覚え書きの塊、xmp は XMP の塊を尋ねる。
 * - lazy は IWICBitmap を必要なときに置く形で作り (copied は写し、locked は Lock まで)、eager はすぐに置く形で作る。memory は画素を渡して作る。
 * - half から kept-eager は、JPEG の絵を、半分 (half) か他の (scaled) 大きさ、切り抜き、90 度の回転、索引の形式 (indexed) か CMYK (inked) への変換で写す。sampled は絵からパレットを
 *   選び、kept は絵から IWICBitmap を必要なときに読む形で作り (copied は写しまで)、kept-eager はすぐに読む形で作る。view は絵を毎回読む
 *   形で作って、写すか Lock する。
 * - 他は、絵を一つ、覚え書きの読み手とパレットと形式の変換を含めて読む。
 */
#include "wicmeta.h"
#include "wicfiles.h"

IMPORT HANDLE WINAPI CreateFileA(LPCSTR name, DWORD access, DWORD share, void *security, DWORD how, DWORD flags, HANDLE template);
IMPORT BOOL WINAPI DeleteFileA(LPCSTR name);

#define COUNT_OF(list) (sizeof(list) / sizeof(list)[0])

/* ビットマップと、読んだ絵への動作。 */
enum { LAZY, LAZY_COPIED, LAZY_LOCKED, EAGER, FROM_MEMORY, FROM_MEMORY_COPIED, BITMAP_ACTS };
enum { SCALED_HALF, SCALED_OTHER, CLIPPED, TURNED, INDEXED, INKED, SAMPLED, KEPT_LAZY, KEPT_LAZY_COPIED, KEPT_EAGER, VIEW_COPIED, VIEW_LOCKED, FRAME_ACTS };
enum { CMYK = FIRST_ACT, CMYK_ASKED, CMYK_BACK, CMYK_SAME, SCALED, NAMED, GIF_DECODER, GIF_FRAME, GIF_PIXELS, SLASH, BLOCK, XMP, ON_BITMAPS, ON_FRAMES = ON_BITMAPS + BITMAP_ACTS, PICTURES = ON_FRAMES + FRAME_ACTS };
static const char *const LABELS[] = {FACTORIES, "cmyk", "cmyk-asked", "cmyk-back", "cmyk-same", "scaler", "filename", "gif-decoder", "gif-frame", "gif-pixels", "slash", "block", "xmp", "lazy", "lazy-copied", "lazy-locked", "eager", "memory", "memory-copied", "half", "scaled", "clipped", "turned", "indexed", "inked", "sampled", "kept", "kept-copied", "kept-eager", "view-copied", "view-locked", "bmp", "bmp8", "gif", "png", "png-plain", "jpeg", "jpeg-gray"};
#define MASKED 31u

static const char *const NAMES[] = {
    "advapi32.dll", "avrt.dll", "bcrypt.dll", "bcryptprimitives.dll", "cfgmgr32.dll", "clbcatq.dll", "coloradapterclient.dll",
    "combase.dll", "coremessaging.dll", "crypt32.dll", "cryptbase.dll", "d2d1.dll", "d3d11.dll", "devobj.dll", "dwmapi.dll", "dwrite.dll",
    "dxcore.dll", "dxgi.dll", "gdi32.dll", "gdi32full.dll", "icm32.dll", "imm32.dll", "kernel.appcore.dll", "ksuser.dll", "mscms.dll", "msctf.dll",
    "msvcp_win.dll", "msvcrt.dll", "ole32.dll", "oleaut32.dll", "olepro32.dll", "photometadatahandler.dll", "powrprof.dll", "profapi.dll", "propsys.dll", "psapi.dll",
    "rpcrt4.dll", "sechost.dll", "setupapi.dll", "shcore.dll", "shell32.dll", "shlwapi.dll", "ucrtbase.dll", "umpdc.dll", "user32.dll",
    "uxtheme.dll", "version.dll", "win32u.dll", "windows.storage.dll", "windowscodecs.dll", "windowscodecsext.dll", "winmm.dll",
    "wintrust.dll", "wldp.dll",
};

static __declspec(align(4)) unsigned char pixels[9 * 7 * 4];

/* 源を形式 `format` にして全て写す。 */
static HRESULT converted(void *source, const GUID *format) {
    void *converter = NULL;
    HRESULT hr;
    CALL1(wic, NEW_CONVERTER, &converter);
    CALL7(converter, INITIALIZE, source, format, 0, NULL, 0, 0, 0);
    hr = CALL4(converter, COPY_PIXELS, NULL, 9 * 4, sizeof pixels, pixels);
    RELEASE(converter);
    return hr;
}

/* 源を半分の大きさにして写す。 */
static HRESULT scaled(void *source) {
    void *scaler = NULL;
    HRESULT hr;
    CALL1(wic, NEW_SCALER, &scaler);
    CALL4(scaler, INITIALIZE, source, 4, 3, 3);
    hr = CALL4(scaler, COPY_PIXELS, NULL, 9 * 4, sizeof pixels, pixels);
    RELEASE(scaler);
    return hr;
}

/* 絵の読み方のどこまでを行うか。 */
enum { DECODER_ONLY, FRAME_ONLY, PIXELS_ONLY, WHOLE };

/* 絵 `number` のファイルをメモリから `depth` まで読む (WHOLE は、覚え書きの読み手とパレットを作って画素を写す)。 */
static HRESULT picture(DWORD number, int depth) {
    void *stream = NULL, *decoder = NULL, *frame = NULL, *reader = NULL, *palette = NULL;
    HRESULT hr;
    DWORD i, at = 0;
    for (i = 0; i < number; i++) {
        at += files[i].size;
    }
    CALL1(wic, NEW_STREAM, &stream);
    CALL2(stream, STREAM_FROM_MEMORY, small + at, files[number].size);
    hr = CALL4(wic, DECODER_STREAM, stream, NULL, 0, &decoder);
    if (depth != DECODER_ONLY) {
        hr = CALL2(decoder, DECODER_FRAME, 0, &frame);
        if (depth == WHOLE) {
            if (CALL1(frame, FRAME_METADATA, &reader) == 0) {
                RELEASE(reader);
            }
            CALL1(wic, NEW_PALETTE, &palette);
            CALL1(frame, COPY_PALETTE, palette);
            RELEASE(palette);
        }
        if (depth != FRAME_ONLY) {
            hr = converted(frame, &formats[F_PBGRA].guid);
        }
        RELEASE(frame);
    }
    RELEASE(decoder);
    RELEASE(stream);
    return hr;
}

/* 絵のファイルを名前で読む。 */
static HRESULT named(void) {
    static const WCHAR path[] = {'w', 'i', 'c', 'm', 'o', 'd', 's', '.', 't', 'm', 'p', 0};
    void *decoder = NULL;
    HRESULT hr;
    DWORD done = 0;
    HANDLE file = CreateFileA("wicmods.tmp", 0x40000000u, 0, NULL, 2, 0x80, NULL);
    WriteFile(file, small, files[0].size, &done, NULL);
    CloseHandle(file);
    hr = CALL5(wic, DECODER_FILE, path, NULL, 0x80000000u, 0, &decoder);
    if (decoder != NULL) {
        RELEASE(decoder);
    }
    DeleteFileA("wicmods.tmp");
    return hr;
}

/* 絵 `number` のファイルか一つ目の絵 (`inner`) の覚え書きに、名前 `name` を尋ねる。 */
static HRESULT noted(DWORD number, int inner, const char *name) {
    void *stream = NULL, *decoder = NULL, *frame = NULL, *reader = NULL;
    WCHAR text[32];
    DWORD value[8] = {0};
    HRESULT hr;
    DWORD i, at = 0;
    for (i = 0; i < number; i++) {
        at += files[i].size;
    }
    CALL1(wic, NEW_STREAM, &stream);
    CALL2(stream, STREAM_FROM_MEMORY, small + at, files[number].size);
    CALL4(wic, DECODER_STREAM, stream, NULL, 0, &decoder);
    if (inner) {
        CALL2(decoder, DECODER_FRAME, 0, &frame);
        CALL1(frame, FRAME_METADATA, &reader);
        RELEASE(frame);
    } else {
        CALL1(decoder, DECODER_METADATA, &reader);
    }
    widen(text, name);
    hr = CALL2(reader, READER_GET, text, value);
    if (hr == 0) {
        RELEASE((void *)value[2]);
    }
    RELEASE(reader);
    RELEASE(decoder);
    RELEASE(stream);
    return hr;
}

/* ビットマップへの動作 `act`。 */
static HRESULT on_bitmap(DWORD act) {
    void *bitmap = NULL, *lock = NULL;
    HRESULT hr;
    if (act == FROM_MEMORY || act == FROM_MEMORY_COPIED) {
        hr = CALL7(wic, NEW_BITMAP_MEMORY, 9, 7, &formats[F_BGRA].guid, 9 * 4, sizeof pixels, pixels, &bitmap);
    } else {
        hr = CALL5(wic, NEW_BITMAP, 9, 7, &formats[F_BGRA].guid, act == EAGER ? 2 : 1, &bitmap);
    }
    if (act == LAZY_COPIED || act == FROM_MEMORY_COPIED) {
        hr = CALL4(bitmap, COPY_PIXELS, NULL, 9 * 4, sizeof pixels, pixels);
    }
    if (act == LAZY_LOCKED) {
        hr = CALL3(bitmap, LOCK, NULL, 1, &lock);
        RELEASE(lock);
    }
    RELEASE(bitmap);
    return hr;
}

/* JPEG の絵への動作 `act`。 */
static HRESULT on_frame(DWORD act) {
    void *stream = NULL, *decoder = NULL, *frame = NULL, *made = NULL;
    WICRECT rect = {1, 1, 4, 3};
    HRESULT hr = -1;
    DWORD i, at = 0;
    for (i = 0; i < 5; i++) {
        at += files[i].size;
    }
    CALL1(wic, NEW_STREAM, &stream);
    CALL2(stream, STREAM_FROM_MEMORY, small + at, files[5].size);
    CALL4(wic, DECODER_STREAM, stream, NULL, 0, &decoder);
    CALL2(decoder, DECODER_FRAME, 0, &frame);
    switch (act) {
    case SCALED_HALF:
    case SCALED_OTHER:
        CALL1(wic, NEW_SCALER, &made);
        hr = CALL4(made, INITIALIZE, frame, act == SCALED_HALF ? 5 : 7, 4, 3);
        break;
    case CLIPPED:
        CALL1(wic, NEW_CLIPPER, &made);
        hr = CALL2(made, INITIALIZE, frame, &rect);
        break;
    case TURNED:
        CALL1(wic, NEW_FLIP, &made);
        hr = CALL2(made, INITIALIZE, frame, 1);
        break;
    case INDEXED:
        CALL1(wic, NEW_CONVERTER, &made);
        hr = CALL7(made, INITIALIZE, frame, &formats[F_IDX8].guid, 0, NULL, 0, 0, 12);
        break;
    case INKED:
        CALL1(wic, NEW_CONVERTER, &made);
        hr = CALL7(made, INITIALIZE, frame, &formats[F_CMYK].guid, 0, NULL, 0, 0, 0);
        break;
    case SAMPLED:
        CALL1(wic, NEW_PALETTE, &made);
        hr = CALL3(made, PALETTE_BITMAP, frame, 4, 0);
        break;
    default:
        hr = CALL3(wic, NEW_BITMAP_SOURCE, frame, act == KEPT_EAGER ? 2 : act == VIEW_COPIED || act == VIEW_LOCKED ? 0 : 1, &made);
        break;
    }
    if (act == VIEW_LOCKED) {
        void *lock = NULL;
        hr = CALL3(made, LOCK, NULL, 1, &lock);
        RELEASE(lock);
    } else if (hr == 0 && act != SAMPLED && act != KEPT_LAZY && act != KEPT_EAGER) {
        hr = CALL4(made, COPY_PIXELS, NULL, 9 * 4, sizeof pixels, pixels);
    }
    if (made != NULL) {
        RELEASE(made);
    }
    RELEASE(frame);
    RELEASE(decoder);
    RELEASE(stream);
    return hr;
}

static HRESULT make(DWORD which, void **object) {
    void *bitmap = NULL, *converter = NULL;
    HRESULT hr = made_factory(which, object);
    BOOL can = FALSE;
    if (which < FIRST_ACT) {
        return hr;
    }
    wic = *object;
    switch (which) {
    case CMYK:
    case SCALED:
        CALL5(wic, NEW_BITMAP, 9, 7, &formats[F_BGR24].guid, 1, &bitmap);
        hr = which == CMYK ? converted(bitmap, &formats[F_CMYK].guid) : scaled(bitmap);
        RELEASE(bitmap);
        return hr;
    case CMYK_ASKED:
    case CMYK_BACK:
    case CMYK_SAME:
        CALL1(wic, NEW_CONVERTER, &converter);
        hr = CALL3(converter, CAN_CONVERT, &formats[which == CMYK_ASKED ? F_BGR24 : F_CMYK].guid, &formats[which == CMYK_BACK ? F_BGR24 : F_CMYK].guid, &can);
        RELEASE(converter);
        return hr;
    case NAMED:
        return named();
    case SLASH:
        return noted(3, 1, "none");
    case BLOCK:
        return noted(3, 1, "/iTXt");
    case XMP:
        return noted(3, 1, "/iTXt/xmp");
    default:
        if (which < SLASH) {
            return picture(2, (int)(which - GIF_DECODER));
        }
        if (which < ON_FRAMES) {
            return on_bitmap(which - ON_BITMAPS);
        }
        return which < PICTURES ? on_frame(which - ON_FRAMES) : picture(which - PICTURES, WHOLE);
    }
}

#include "madeset.h"
