/*
 * IWICMetadataQueryReader の、数の名前 ({ushort=…} など) の書き方と、番目の置き場所の測定。JPEG の app0 は番号を名前に持つので、読んだ数が
 * 答えに見える。ファイルは wicstepfiles.h の初めの二つ (PNG・JPEG)。
 */
#include "wicasked.h"
#include "wicstepfiles.h"

/* 番目と、余りの書き方。 */
static const char *const png[] = {
    "/[0]tEXt[1]/{str=Title}", "/[1]tEXt[0]/{str=Title}", "/[0]tEXt[x]", "/tEXt[1][0]/{str=Title}", "/tEXt[1]x/{str=Title}", "/tEXt{}", "/tEXt{}/{str=Software}", "/{wstr=tEXt}[1]/{str=Title}", "/{wstr=tEXt}[1]x/{str=Title}",
    "/{wstr=tEXt}x[1]/{str=Title}", "/{wstr=tEXt}x", "/{wstr=tEXt}[x]", "/{wstr=tEXt}[]", "/tEXt[]", "/tEXt[1", "/tEXt[4294967295]", "/tEXt[9]", "/{wstr=tEXt", "/{wstr=}", "/{wstr=TEXT}", "/sRGB/RenderingIntent[0]",
    "/sRGB/RenderingIntent[1]", "/sRGB/RenderingIntent[x]", "/sRGB/RenderingIntent{}", "/sRGB/RenderingIntent[4294967295]", "/sRGB/[1]RenderingIntent", "/sRGB/[x]RenderingIntent", "/sRGB/[0]none", "/sRGB/[0]{ushort=1}",
    "/sRGB/{ushort=1}[0]", "/sRGB/[0]", "/sRGB/[0]/", "/sRGB/{ushort=1}/", "/sRGB/none/", "/sRGB/none/{", "/sRGB/{guid=none}", "/sRGB/{guid=568D8936-C0A9-4923-905D-DF2B38238FBC}",
    "/sRGB/{guid=00000000-0000-0000-0000-000000000000}", "/sRGB/tEXt[0]", "/sRGB/[0]tEXt", "/tEXt/{str=Software}[0]", "/tEXt/Software[0]", "/tEXt/{str=Title}[1]", "/tEXt/[0]", "/tEXt/[0]{}", "/tEXt/[0]tEXt",
    "/tEXt/{guid=568D8936-C0A9-4923-905D-DF2B38238FBC}", "/tEXt/Software/", "/tEXt/none/", "/tEXt/{}/", "/iTXt/xmp[1]", "/iTXt/xmp[x]", "/iTXt/xmp[4294967295]", "/iTXt/[0]none", "/iTXt/{ushort=6}", "/iTXt/xmp/{}",
    "/iTXt/xmp/{str=x}", "/iTXt/xmp/[0]", "/iTXt/xmp/[0]x", "/iTXt/{guid=568D8936-C0A9-4923-905D-DF2B38238FBC}", "/iTXt/{guid=9F1C3D7A-1F3A-4E29-8F5D-000000000000}", "/iTXt/xmp{}", "/iTXt/Keyword/", "/iTXt/{wstr=xmp}/",
    "/iTXt/[0]Keyword", "/unknown/[0]", "/unknown/[0]{}", "/unknown/{}/", "/unknown/{}/x", "/unknown/{}[0]", "/unknown/{wstr=}", "/unknown/{ushort=1}/", "/unknown/{guid=568D8936-C0A9-4923-905D-DF2B38238FBC}", "/unknown/tEXt/x",
    "/unknown[0]/", "/{guid=568D8936-C0A9-4923-905D-DF2B38238FBC}[1]/{str=Title}", "/[1]{guid=568D8936-C0A9-4923-905D-DF2B38238FBC}/{str=Title}", "/{GUID=568D8936-C0A9-4923-905D-DF2B38238FBC}",
    "/{guid=00000000-0000-0000-0000-000000000000}", "/[1]{wstr=tEXt}/{str=Title}", "/[1]", "/[4294967294]tEXt", "/[00000000000000000001]tEXt", "/[18446744073709551617]tEXt", "/{wstr=none}", "/{wstr=none}[x]", "/{ushort=1}[x]",
    "/{ushort=1}/", "/{str=tEXt}[x]", "/{str=tEXt}/", "/{str=", "/{ushort=x", "/{ushort=1", "/tEXt\\[1]", "/tEXt\\{", "/{wstr=tE\\Xt}", "/{wstr\\=tEXt}", "/{wstr=tEXt\\", "/{wstr=tEXt\\}", "/sRGB/Rendering\\Intent", "/sRGB/\\/",
    "/tEXt/\\", "/\\", "/tEXt/{str=Soft\\\\ware}", "/tEXt/{str=Soft=ware}", "/tEXt/{str=Soft{ware}", "/tEXt/{str==}", "/bKGD/", "/bKGD/{ushort=1}", "/tIME/{ushort=6}", "/tIME/{ushort=7}", "/[2147483647]tEXt", "/[2147483648]tEXt",
    "/[4294967293]tEXt", "/[1000000000]tEXt", "/[3000000000]tEXt", "/tEXt[2147483647]", "/tEXt{}[1]/{str=Title}", "/tEXt[1]{}/{str=Title}", "/[1]tEXt{}/{str=Title}", "/tEXt{}{}", "/tEXt{}x", "/tEXt{}/", "/tEXt/{str=Software}{}",
    "/tEXt/{str=Software}x/y", "/tEXt/{str=Software}[0]x", "/tEXt/{str=Software}{}x", "/tEXt/{str=Software}{}/", "/tEXt/{str=Software}{}[0]", "/tEXt/{}{str=Software}", "/tEXt/{}Software", "/tEXt/{str=none}x",
    "/tEXt/{str=none}x/y", "/sRGB/{}{ushort=1}", "/sRGB/{}RenderingIntent", "/sRGB/{ushort=1}{x}", "/sRGB/none{x}", "/iTXt/xmp{}x", "/iTXt/xmp{}/x", "/iTXt/xmp[0]x", "/iTXt/{wstr=xmp}x", "/iTXt/{str=xmp}x", "/iTXt/{str=xmp}[0]",
    "/iTXt/{str=xmp}/x", "/iTXt/{ushort=6}/x", "/iTXt/{ushort=6}/{ushort=1}", "/unknown/{}{}", "/unknown/{}x", "/unknown/{}{str=x}", "/unknown/x{}", "/unknown/{str=x}{}", "/{}{wstr=tEXt}", "/none{x}", "/none{}", "/{ushort=x}{x}",
    "/[1]tEXt[x]", "/[1]{wstr=tEXt}[x]", "/[x]{x}", "/tEXt[x]{x}", "/tEXt{x}[x]", "/tEXt{}[x]", "/none[1]", "/sRGB/tEXt{}", "/tEXt/{str=Software}\\", "/tEXt/{str=Software}]", "/[100]tEXt", "/[255]tEXt", "/[256]tEXt",
    "/[32767]tEXt", "/[32768]tEXt", "/[65535]tEXt", "/[65536]tEXt", "/[99999]tEXt", "/[100000]tEXt", "/[1000000]tEXt", "/[16777216]tEXt", "/[99999999]tEXt", "/[999999999]tEXt", "/{}tEXt", "/tEXt/{str=Software}x[x]",
    "/tEXt/{str=Software}x{x}", "/iTXt/[1]xmp[x]", "/sRGB/[0]none[x]", "/iTXt/[0]{str=xmp}", "/tEXt/{str=Software}\\x", "/sRGB/{}{x}", "/sRGB/{}[0]{}", "/tEXt{}{}{}", "/tEXt{}{}[1]{}/{str=Title}",
};

static const char *const jpeg[] = {
    "/app0/[0]", "/app0/[0]{}", "/app0/{}/", "/app0/{}[0]", "/app0/{ushort=0}[0]", "/app0/{ushort=0}[1]", "/app0/{ushort=0}[x]", "/app0/{ushort=0}{}", "/app0/{ushort=9}/", "/app0/x/", "/app0/[0]x", "/app0/tEXt", "/app0/[0]tEXt",
    "/app0/{guid=568D8936-C0A9-4923-905D-DF2B38238FBC}", "/app0/{str=}", "/app0/{wstr=}", "/app0/{ushort=x}/", "/app0/{ushort=1", "/app0/{ushort=x", "/app0/{ushort=1\\}", "/app0/{ushort=\\1}", "/app0/{ushort=1}2", "/com/[0]",
    "/com/{str=}", "/com/{wstr=}", "/com/{str=textentry}", "/app0/{}{ushort=1}", "/app0/{}1", "/app0/{ushort=0}{}/", "/app0/{ushort=0}x/", "/luminance/TableEntry{}",
};

/* 数の書き方。頭に /app0/ を付けて尋ねる。 */
static const char *const numbers[] = {
    "{ushort=+ 1}", "{ushort=- 0 }", "{ushort= (0)}", "{ushort=(0) }", "{ushort=-(0)}", "{ushort=(0-)}", "{ushort=(+0)}", "{ushort=-0-}", "{ushort=0+ }", "{ushort=0-}", "{ushort=1,0,0}", "{ushort=1,e0}", "{ushort=1.5,}",
    "{ushort=1.,5}", "{ushort=.,1}", "{ushort=.1,}", "{ushort=1e1,0}", "{ushort=1e+}", "{ushort=1e-}", "{ushort=1e0 }", "{ushort=1e0-}", "{ushort=1e0+}", "{ushort=(1e0)}", "{ushort=-0e0}", "{ushort=+0.4}", "{ushort=1.e0}",
    "{ushort=1.e}", "{ushort=.e0}", "{ushort=.0e0}", "{ushort=-}", "{ushort=+}", "{ushort=()}", "{ushort=( )}", "{ushort= }", "{ushort=(}", "{ushort=)}", "{ushort=,}", "{ushort=1e0.5}", "{ushort=1e0e0}", "{ushort=1\x7f}",
    "{ushort=1\f}", "{ushort=\f1}", "{ushort=\v1}", "{ushort=1\xa0}", "{ushort=1\n}", "{ushort=\x85 1}", "{ushort=1a}", "{ushort=a1}", "{ushort=0b1}", "{ushort=1h}", "{ushort=1f}",
    "{ushort=1L}", "{ushort=1e0d0}", "{ushort=1D+0}", "{ushort=1.0e+0}", "{ushort=+&H1}", "{ushort=&H 1}", "{ushort=& H1}", "{ushort=&H1.0}", "{ushort=&H+1}", "{ushort=&O}", "{ushort=&}", "{ushort=&O 1}", "{ushort=&O177777}",
    "{ushort=&O200000}", "{ushort=&O0001}", "{ushort=&7}", "{ushort=&8}", "{ushort=&H00000001}", "{ushort=&H000000001}", "{ushort=&H0000000000001}", "{ushort=&Hffff}", "{ushort=&HaBcD}", "{ushort=&H0010001}",
    "{ushort=&O00000000000000000000001}", "{ushort=0e5}", "{ushort=0e28}", "{ushort=0e29}", "{ushort=0e100}", "{ushort=0e308}", "{ushort=0e309}", "{ushort=0e398}", "{ushort=1e-99}", "{ushort=1e-1000}", "{ushort=1e-32768}",
    "{ushort=1e-32769}", "{ushort=1e-99999999999}", "{ushort=0e-99999999999}", "{ushort=1e99999999999}", "{ushort=0e99999999999}", "{ushort=100000e-5}", "{ushort=0.00001e5}", "{ushort=1000000000000000000000000000000000000e-36}",
    "{ushort=0.0000000000000000000000000000000000001e37}", "{ushort=10000000000000000000000000000000000001e-37}", "{ushort=0.000000000000000000000000000000000000e38}", "{ushort=1e4}", "{ushort=6.55354e4}", "{ushort=6.55355e4}",
    "{ushort=655354e-1}", "{ushort=655355e-1}", "{ushort=1.5e0}", "{ushort=25e-1}", "{ushort=2.4999999999}", "{ushort=0e1e}", "{long=1}", "{long=922337203685477}", "{long=922337203685478}", "{long=-922337203685477}",
    "{long=-922337203685478}", "{long=999999999999999}", "{long=1000000000000000}", "{long=99999999999999999}", "{long=100000000000000000}", "{long=999999999999999999}", "{long=1000000000000000000}", "{long=4611686018427387904}",
    "{long=922337203685477.5807}", "{long=922337203685477.5808}", "{long=0.5}", "{long=1.5}", "{long=2.5}", "{long=-0.5}", "{long=-0.6}", "{long=1e14}", "{long=1e15}", "{long=&H10000}", "{long=&HFFFF}", "{long=&HFFFFFFFF}",
    "{long=&H100000000}", "{long=&H1000000000000}", "{long=&H7FFFFFFFFFFFFFFF}", "{long=&H10000000000000000}", "{long=&O1}", "{long=1.00005}", "{long=1.50004}", "{long=1.50005}", "{long=1.50006}", "{long=2.50004}",
    "{long=2.50006}", "{ulong=1}", "{ulong=922337203685477}", "{ulong=922337203685478}", "{ulong=999999999999999}", "{ulong=1000000000000000}", "{ulong=1844674407370955}", "{ulong=1844674407370956}", "{ulong=1000000000000000000}",
    "{ulong=-0.5}", "{ulong=-0.6}", "{ulong=-1}", "{ulong=1.5}", "{ulong=2.5}", "{ulong=2.50004}", "{ulong=2.50006}", "{ulong=&HFFFF}", "{ulong=&HFFFFFFFF}", "{ulong=&H100000000}", "{ulong=&HFFFFFFFFFFFFFFFF}", "{float=&HFFFF}",
    "{float=&HFFFFFFFF}", "{float=&H7FFF}", "{float=&H8000}", "{float=3.4028234e38}", "{float=3.4028235e38}", "{float=3.40282356e38}", "{float=3.40282357e38}", "{float=-3.5e38}",
    "{float=0.50000003}", "{float=2.4999999}", "{float=2.49999999}", "{float=1e-50}", "{float=-1e-50}", "{float=-1e-400}", "{float=(0)}", "{float=(0.4)}", "{float=(1)}", "{float=1,0}",
    "{float=0e400}", "{float=&H1 }", "{float=-&H1}", "{double=&HFFFF}", "{double=&HFFFFFFFF}", "{double=&H7FFF}", "{double=&H8000}", "{double=&H100000000}", "{double=1.7976931348623157e308}", "{double=1.7976931348623158e308}",
    "{double=1.7976931348623159e308}", "{double=2.5000000000000001}", "{double=2.5000000000000003}", "{double=2.50000000000000022204460492503130808472633361816406250}",
    "{double=2.50000000000000022204460492503130808472633361816406251}", "{double=0.49999999999999997}", "{double=0.49999999999999994}", "{double=1e-400}", "{double=0e400}", "{double=-0.5}", "{double=-0.50000000000000006}",
    "{int=&HFFFF}", "{int=&H7FFF}", "{int=&H10000}", "{int=&H7FFFFFFF}", "{int=&H80000000}", "{int=&H100000000}", "{int=-0.5}", "{int=-2147483648}", "{int=-2147483648.5}", "{int=-2147483648.6}", "{int=2147483648}", "{int=2.5}",
    "{int=0,0}", "{uint=&HFFFF}", "{uint=&H10000}", "{uint=4294967295}", "{uint=4294967295.4}", "{uint=4294967295.5}", "{uint=-0.5}", "{uint=-0.6}", "{short=&HFFFE}", "{short=&H7FFF}", "{short=&H8000}", "{short=&HFFFFFFFF}",
    "{short=&HFFFF0001}", "{short=32767.4}", "{short=32767.5}", "{short=-32768.5}", "{short=-32768.6}", "{char=&H7F}", "{char=&H80}", "{char=&H00FF}", "{char=&HFFFF}", "{char=&HFFFFFFFF}", "{char=127.4}", "{char=127.5}",
    "{char=-128.5}", "{char=-128.6}", "{char=-0.5}", "{uchar=&HFFFF}", "{uchar=&H0001}", "{uchar=255.4}", "{uchar=255.5}", "{uchar=-0.5}", "{uchar=-0.6}", "{uchar=A}",
    "{ushort=\xa0 1}", "{ushort=\x1c 1}", "{ushort=\x1f 1}", "{ushort=\x85\xa0 1}", "{ushort=0e6}", "{ushort=0e7}", "{ushort=0e8}", "{ushort=0e9}", "{ushort=0e10}", "{ushort=0e11}", "{ushort=0e12}", "{ushort=0e13}",
    "{ushort=0e14}", "{ushort=0e15}", "{ushort=0e16}", "{ushort=0e17}", "{ushort=0e18}", "{ushort=0e19}", "{ushort=0e20}", "{ushort=0e21}", "{ushort=0e22}", "{ushort=0e23}", "{ushort=0e24}", "{ushort=0e25}", "{ushort=0e26}",
    "{ushort=0e27}", "{ushort=00e5}", "{ushort=0.0e20}", "{ushort=0.00e21}", "{ushort=0,0e18}", "{ushort=1e5}", "{ushort=1e18}", "{ushort=1e-99999}", "{ushort=1e-100000}", "{ushort=1e-999999}", "{ushort=1e-1000000}",
    "{ushort=1e00000000001}", "{ushort=1e-00000000000001}", "{ushort=1e2147483647}", "{ushort=1e-2147483647}", "{ushort=1e-2147483648}", "{ushort=1e-65536}", "{ushort=1e32767}", "{ushort=0e32767}", "{ushort=&HFFFFFFFF}",
    "{ushort=&HFFFF8000}", "{ushort=&H1000000000}", "{ushort=&H100000000}", "{ushort=&O37777777777}", "{ushort=&O40000000000}", "{ushort=&O77777777777}", "{ushort=&O100000000000}", "{ushort=&O1000000000000}",
    "{ushort=&H10000000000}", "{ushort=&H100000000000}", "{uint=4294967295.6}", "{uint=4294967295.9}", "{uint=4294967295.50001}", "{uint=4294967296.1}", "{uint=4294967294.5}", "{uint=0e10}", "{uint=0e11}", "{uint=0e19}",
    "{uint=0e20}", "{uint=0e21}", "{uint=&O37777777777}", "{uint=&O40000000000}", "{uint=&O77777777777}", "{uint=&O100000000000}", "{uint=&H1000000000}", "{uint=&H10000000000}", "{uint=&H100000000000}", "{ulong=4294967295}",
    "{ulong=4294967295.5}", "{ulong=4294967295.6}", "{ulong=4294967296}", "{ulong=&H1000000000}", "{ulong=&O100000000000}", "{long=2147483647}", "{long=2147483648}", "{long=4294967295}", "{long=-2147483648}", "{long=-2147483649}",
    "{long=2147483647.5}", "{long=0e20}", "{int=0e9}", "{int=0e10}", "{int=0e11}", "{int=0e19}", "{int=0e20}", "{int=&O37777777777}", "{int=&O100000000000}", "{short=&HFFFF8000}", "{short=&HFFFF7FFF}", "{short=&H80000000}",
    "{short=0e10}", "{short=0e11}", "{short=0e19}", "{short=0e20}", "{char=&HFF80}", "{char=&HFF7F}", "{char=&H8001}", "{char=&HFFFFFF80}", "{char=&HFFFFFF7F}", "{char=&H100}", "{char=0e10}", "{char=0e11}", "{char=0e19}",
    "{char=0e20}", "{uchar=&HFFFFFFFF}", "{uchar=&HFFFFFF00}", "{uchar=0e10}", "{uchar=0e11}", "{uchar=0e19}", "{uchar=0e20}", "{double=2.50000000000000023}", "{double=2.500000000000000223}", "{double=2.5000000000000002221}",
    "{double=2.50000000000000022205}", "{double=2.500000000000000222045}", "{double=2.500000000000000222044605}", "{double=2.500000000000000222044604926}", "{double=2.5000000000000002220446049251}",
    "{double=2.50000000000000022204460492504}", "{double=2.500000000000000222044604925032}", "{double=2.5000000000000002220446049250314}", "{double=2.5000000000000002220446049250313081}",
    "{double=2.500000000000000222044604925031308084727}", "{double=&H1000000000}", "{double=&H10000000000}", "{double=&H100000000000}", "{double=&H1000000000000}", "{double=&O100000000000}", "{double=&O1000000000000}",
    "{double=0e32767}", "{double=1e-32768}", "{double=&H80000000}", "{float=&H1000000000}", "{float=&H100000000}", "{float=&H80000000}", "{float=&O100000000000}",
    "{float=0e32767}",
    "{double=2.5000000000000002229}", "{double=2.5000000000000002225}", "{double=25000000000000002223e-16}", "{double=2.500000000000000222999999}", "{ulong=0e10}", "{ulong=0e19}", "{ulong=0e20}",
    "{long=0e9}", "{long=0e10}", "{double=&H10000000000000}", "{double=&H1000000000000000}", "{double=&H10000000000000000}", "{double=&H10000000000000000000}", "{double=&H100000000000000000000000000000}",
    "{double=&H1000000000000000000000000000000}", "{ushort=1e10000000}", "{ushort=1e100000000}", "{ushort=1e999999999}", "{ushort=1e1000000000}", "{ushort=1e-10000000}", "{ushort=1e-100000000}", "{ushort=1e-999999999}",
};

/* 新しいデコーダーごとに一つだけ尋ねる。iTXt は二つ目の tEXt より前に居るので、そこまで塊を作ると最後のエラーが 0 になる。 */
static const char *const fresh[] = {
    "/tEXt[1]x/{str=Title}", "/tEXt[1][0]/{str=Title}", "/[1]tEXt[0]/{str=Title}", "/[1]tEXt[x]/{str=Title}", "/[1]tEXt{}x", "/[1]tEXt]", "/{wstr=tEXt}[1]x", "/[9]tEXt/{x}", "/none", "/[1]tEXt/{x}", "/[1]tEXt", "/[1]tEXt/none",
    "/unknown", "/{guid=1B7CFAF4-713F-473C-BBCD-6137425FAEAF}", "/iTXt/[x]none", "/iTXt/none/{x}",
};

static void tell(void *reader, const char *text) {
    void *inner = asked(reader, text, 0);
    if (inner != NULL) {
        RELEASE(inner);
    }
}

void entry(void) {
    DWORD i, k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    for (i = 0; i < 2; i++) {
        const unsigned char *data = small + (i == 0 ? 0 : files[0].size);
        void *decoder = decoder_of(data, files[i].size), *frame, *reader;
        CALL2(decoder, DECODER_FRAME, 0, &frame);
        CALL1(frame, FRAME_METADATA, &reader);
        put(files[i].name);
        put("\r\n");
        for (k = 0; k < (i == 0 ? sizeof png / sizeof *png : sizeof jpeg / sizeof *jpeg); k++) {
            tell(reader, i == 0 ? png[k] : jpeg[k]);
        }
        for (k = 0; i == 1 && k < sizeof numbers / sizeof *numbers; k++) {
            static const char head[] = "/app0/";
            char text[128];
            DWORD at;
            for (at = 0; at < 6; at++) {
                text[at] = head[at];
            }
            for (at = 0; numbers[k][at] != 0; at++) {
                text[at + 6] = numbers[k][at];
            }
            text[at + 6] = 0;
            tell(reader, text);
        }
        RELEASE(reader);
        RELEASE(frame);
        RELEASE(decoder);
    }
    put("fresh\r\n");
    for (k = 0; k < sizeof fresh / sizeof *fresh; k++) {
        void *decoder = decoder_of(small, files[0].size), *frame, *reader;
        CALL2(decoder, DECODER_FRAME, 0, &frame);
        CALL1(frame, FRAME_METADATA, &reader);
        tell(reader, fresh[k]);
        RELEASE(reader);
        RELEASE(frame);
        RELEASE(decoder);
    }
    RELEASE(wic);
    ExitProcess(42);
}
