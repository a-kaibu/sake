/*
 * IWICMetadataQueryReader の名前の書き方の測定: 名前ごとの答え・最後のエラー・種類と、返した読み手の居場所 (GetLocation)、返した読み手に
 * 同じように尋ねた答えを書く。ファイルは wicstepfiles.h の初めの三つ (PNG・JPEG・GIF)。
 */
#include "wicasked.h"
#include "wicstepfiles.h"

static const char *const spelled[] = {
    /* 塊の名前と番目の書き方。 */
    "/TEXT", "/Text", "/text", "/[0]TEXT", "/[00]tEXt", "/[01]tEXt", "/[ 1]tEXt", "/[1 ]tEXt", "/[+1]tEXt", "/[-1]tEXt", "/[0x1]tEXt", "/[]tEXt", "/[1tEXt", "/1]tEXt", "/[1][1]tEXt", "/tEXt[1]", "/[4294967295]tEXt",
    "/[4294967296]tEXt", "/ tEXt", "/tEXt ", "/{tEXt}", "/{str=tEXt}", "/{wstr=tEXt}", "/{guid=9F1C3D7A-1F3A-4E29-8F5D-000000000000}", "/{guid=568D8936-C0A9-4923-905D-DF2B38238FBC}", "/{guid=568d8936-c0a9-4923-905d-df2b38238fbc}/{str=Software}", "/{guid={568D8936-C0A9-4923-905D-DF2B38238FBC}}", "/{guid=568D8936}", "/{guid=}", "/{guid=568D8936-C0A9-4923-905D-DF2B38238FBCx}",
    "/{guid= 568D8936-C0A9-4923-905D-DF2B38238FBC}", "/{guid=1B7CFAF4-713F-473C-BBCD-6137425FAEAF}", "/{guid=568D8936C0A94923905DDF2B38238FBC}", "/[1]none", "/[x]none", "/[4294967296]none", "/none/", "/none/tEXt", "/tEXt/tEXt", "//tEXt", "/tEXt//Software",
    /* 中身の名前の書き方。 */
    "/tEXt/{str=Software", "/tEXt/{str=Software}x", "/tEXt/{str=Software}/", "/tEXt/{str=Software}/x", "/tEXt/{str=Soft", "/tEXt/{str}", "/tEXt/{=Software}", "/tEXt/{}", "/tEXt/{", "/tEXt/}", "/tEXt/{none=Software}",
    "/tEXt/{str=SOFTWARE}", "/tEXt/{Str=Software}", "/tEXt/{ str=Software}", "/tEXt/{str =Software}", "/tEXt/{str= Software}", "/tEXt/{str=Software }", "/tEXt/{str=So\\ftware}", "/tEXt/{str=Soft\\}ware}", "/tEXt/{str=Soft/ware}", "/tEXt[1]/{str=Title}", "/tEXt[1]/{str=Software}", "/tEXt{x}", "/tEXt[x]", "/tEXt]", "/tEXt}", "/tEXt/Software{", "/tEXt/Software[x", "/tEXt/So{ft", "/tEXt/{str=Software}{", "/tEXt/{str=Software}{x}", "/tEXt/{str=Software}[x]",
    "/tEXt/{str=Software}}", "/tEXt/{str=Software}\\/x", "/tEXt\\/Software", "/t\\Ext", "/tEXt\\", "/tEXt/Software\\", "/tEXt/{str=Software\\}", "/tEXt/{str=Software\\}}", "/tEXt/{str\\=Software}", "/tEXt/{str=\\Software}", "/tEXt/{\\str=Software}", "/\\{tEXt}", "/[1\\]tEXt", "/\\[1]tEXt",
    "/tEXt/software", "/tEXt/Software ", "/tEXt/ Software", "/tEXt/none", "/tEXt/{str=none}", "/tEXt/{wstr=none}", "/tEXt/[0]Software", "/tEXt/[1]Software", "/tEXt/{ushort=0}", "/tEXt/{char=1}", "/tEXt/{uint=1}", "/tEXt/{ushort=x}",
    "/sRGB/{str=RenderingIntent}", "/sRGB/{wstr=RenderingIntent}", "/sRGB/{wstr=renderingintent}", "/sRGB/{str=none}", "/sRGB/none", "/sRGB/RenderingIntent/", "/sRGB/RenderingIntent/x", "/sRGB/[0]RenderingIntent", "/sRGB/", "/sRGB/x/y",
    "/[1]sRGB", "/[1]sRGB/RenderingIntent", "/[1]sRGB/none", "/[1]sRGB/{ushort=0}", "/none/{ushort=0}", "/none/{ushort=x}",
    "/iTXt/xmp", "/iTXt/[0]xmp", "/iTXt/[1]xmp", "/iTXt/XMP", "/iTXt/xmp/", "/iTXt/xmp/x", "/iTXt/tEXt", "/iTXt/none", "/iTXt/none/x", "/iTXt/{str=Keyword}", "/iTXt/{wstr=Keyword}", "/xmp", "/xmp/x",
    "/unknown", "/unknown/{}", "/unknown/", "/unknown/x", "/unknown/{str=}", "/unknown/{str=x}", "/[1]unknown/{}",
    "/bKGD/BackgroundColor", "/tIME/Year", "/tIME/year", "/tIME/{ushort=0}",
    /* 数の名前の書き方。 */
    "/app0/{ushort=0}", "/app0/{USHORT=0}", "/app0/{ushort=00}", "/app0/{ushort=0x0}", "/app0/{ushort= 0}", "/app0/{ushort=0 }", "/app0/{ushort=+0}", "/app0/{ushort=-1}", "/app0/{ushort=}", "/app0/{ushort}", "/app0/{ushort=7}", "/app0/{ushort=65535}",
    "/app0/{ushort=65536}", "/app0/{ushort=1.4}", "/app0/{ushort=1e0}", "/app0/{ushort=&H1}", "/app0/{ushort=1,0}", "/app0/{short=0}", "/app0/{uint=0}", "/app0/{int=0}", "/app0/{ulong=0}", "/app0/{long=0}", "/app0/{uchar=0}", "/app0/{char=0}", "/app0/{float=0}",
    "/app0/{double=0}", "/app0/{bool=0}", "/app0/{ushort=1.5}", "/app0/{ushort=2.5}", "/app0/{ushort=0.5}", "/app0/{ushort=.4}", "/app0/{ushort=1.}", "/app0/{ushort=.}", "/app0/{ushort=1e}", "/app0/{ushort=1e1}", "/app0/{ushort=10e-1}", "/app0/{ushort=1E+0}", "/app0/{ushort=1d0}", "/app0/{ushort=0,1}", "/app0/{ushort=,1}",
    "/app0/{ushort=1,}", "/app0/{ushort=(1)}", "/app0/{ushort=1-}", "/app0/{ushort=- 0}", "/app0/{ushort=1 1}", "/app0/{ushort=&O1}", "/app0/{ushort=&h01}", "/app0/{ushort=&HFFFF}", "/app0/{ushort=&H10001}", "/app0/{ushort=99999999999999999999}", "/app0/{ushort=000000000000000000000000000000001}", "/app0/{ushort=\t1}",
    "/app0/{short=-1}", "/app0/{short=32768}", "/app0/{int=-1}", "/app0/{int=65536}", "/app0/{int=1.5}", "/app0/{uint=4294967296}", "/app0/{uint=-1}", "/app0/{long=65536}", "/app0/{long=9223372036854775808}", "/app0/{ulong=18446744073709551615}", "/app0/{ulong=18446744073709551616}", "/app0/{char=-1}", "/app0/{char=128}", "/app0/{char=a}", "/app0/{uchar=256}",
    "/app0/{uchar=-1}", "/app0/{float=1.5}", "/app0/{float=2.5}", "/app0/{float=-0.4}", "/app0/{float=1e39}", "/app0/{double=1.5}", "/app0/{double=1e309}", "/app0/{wstr=1}", "/app0/{str=1}", "/app0/{float=-1}", "/app0/{float=-0.5}", "/app0/{float=-0.6}", "/app0/{float=65535.4}", "/app0/{float=65535.5}", "/app0/{float=70000}", "/app0/{float=1e10}", "/app0/{double=3.5}", "/app0/{double=-1}", "/app0/{uint=65535}", "/app0/{uint=65536}", "/app0/{ulong=65536}", "/app0/{long=-1}", "/app0/{short=-32768}",
    "/app0/{short=-32769}", "/app0/{char=-128}", "/app0/{char=127}", "/app0/{int=2147483647.4}", "/app0/{int=2147483647.5}", "/app0/{ushort=65535.4}", "/app0/{ushort=65535.5}", "/app0/{ushort=-0.5}", "/app0/{ushort=-0.6}", "/app0/{ulong=9223372036854775807}", "/app0/{ulong=9223372036854775808}", "/app0/{ulong=18446744073709551614}", "/app0/{ulong=18446744073709549568}",
    "/app0/{ulong=10000000000000000000}", "/app0/{long=9223372036854775807}", "/app0/{long=-9223372036854775808}", "/app0/{long=9223372036854775000}", "/app0/{short=&HFFFF}", "/app0/{short=&H8001}", "/app0/{short=&H10000}", "/app0/{char=&HFF}", "/app0/{char=&H1}", "/app0/{uchar=&HFF}", "/app0/{uchar=&H100}", "/app0/{int=&HFFFFFFFF}", "/app0/{int=&H1}", "/app0/{uint=&HFFFFFFFF}",
    "/app0/{uint=&H100000000}", "/app0/{long=&H1}", "/app0/{long=&HFFFFFFFFFFFFFFFF}", "/app0/{ulong=&H1}", "/app0/{float=&H2}", "/app0/{double=&H2}", "/app0/{ushort=&H}", "/app0/{ushort=&Hg}", "/app0/{ushort=&H1g}", "/app0/{ushort=&O8}", "/app0/{ushort=&O17}", "/app0/{ushort= &H1}", "/app0/{ushort=&H1 }", "/app0/{ushort=-&H1}", "/app0/{ushort=&1}", "/app0/{ushort=&H0001}", "/app0/{ushort=&h0}",
    "/app0/{ushort=(1}", "/app0/{ushort=1)}", "/app0/{ushort=+1+}", "/app0/{ushort=1+}", "/app0/{ushort=1 -}", "/app0/{ushort=( 1 )}", "/app0/{ushort=(-1)}", "/app0/{short=(1)}", "/app0/{ushort=--1}", "/app0/{ushort=1.0.0}", "/app0/{ushort=1.0,0}", "/app0/{ushort=1,,0}", "/app0/{ushort=1e 0}", "/app0/{ushort=1 e0}", "/app0/{ushort=1e-400}", "/app0/{ushort=0e400}", "/app0/{ushort=1e400}", "/app0/{ushort=1%}",
    "/app0/{ushort=1 .5}", "/app0/{ushort=\r\n1}", "/app0/{ushort=1\v}", "/app0/{ushort=true}", "/app0/{ushort=1.49999999999999999999999999999999999}", "/app0/{ushort=1.50000000000000000000000000000000001}", "/app0/{ushort=2.50000000000000000000000000000000001}", "/app0/{ushort=0.50000000000000000000000000000000001}", "/app0/{double=2.50000000001}",
    "/app0/{guid=none}", "/app0/{guid=287000}", "/app0/[0]{ushort=0}", "/app0/[1]{ushort=1}", "/app0/{str=0}", "/app0/{wstr=0}", "/app0/0", "/app0/x", "/app0/{}", "/app0/{ushort=0}/", "/app0/{ushort=0}/x", "/[1]app0/{ushort=0}", "/com/TextEntry", "/com/{str=TextEntry}", "/com/{wstr=TextEntry}", "/com/none",
    "/luminance/TableEntry", "/chrominance/TableEntry", "/chrominance", "/luminance/none",
    /* 入れ物の違う塊と、ほかの部品の名前。 */
    "/imgdesc/Left", "/imgdesc/{ushort=0}", "/grctlext/Delay", "/logscrdesc/Width", "/logscrdesc/Signature", "/appext/Data", "/commentext/TextEntry", "/appext", "/commentext",
    "/app1", "/app1/ifd", "/app13", "/app2", "/app14", "/ifd", "/exif", "/ifd/exif", "/gps", "/interop", "/subifd", "/thumb", "/irb", "/8bimiptc", "/8bimiptcdigest", "/8bimresinfo", "/iptc", "/iptcdigest", "/xmpbag", "/xmpseq", "/xmpalt", "/xmpstruct",
    "/adobe", "/icc", "/iccp", "/iCCP", "/hist", "/chrm", "/gama", "/bkgd", "/time", "/itxt", "/srgb", "/phys", "/sbit", "/splt", "/ztxt", "/trns", "/exIf", "/dds", "/heif", "/heifhdr", "/heifprops", "/webpanim", "/webpanmf", "/anim", "/anmf", "/jpegcom", "/comment",
    "/chrominance/", "/makernote", "/panasonicrw", "/photoshop", "/tiff", "/unknown1", "/gifcomment", "/jxr", "/dng", "/rating", "/xmp/xmp:Rating", "/xmp/{wstr=x}", "/iptc/{str=City}", "/app13/irb/8bimiptc/iptc/{str=City}",
    /* 塊でない書き方。 */
    "System", "Title", "xmp", " /tEXt", "\\/tEXt", "/\\tEXt", "{str=a}", "[0]", "/[0]", "/[x]", "/[", "/]", "/{", "/}", "/{str=a}", "/{none=a}", "/{str}", "/{=}", "/{char=x}", "/{uint=1}", "/{uint=x}", "/{float=1}", "/{float=x}", "/{bool=1}",
};

static const char *const nested[] = {
    "", "/", "RenderingIntent", "/RenderingIntent", "/renderingintent", "/[0]RenderingIntent", "/{wstr=RenderingIntent}", "/{str=RenderingIntent}", "/none", "/none/x", "/{ushort=0}", "/{ushort=x}", "/{ushort=9}", "/{str=Software}", "/{str=none}", "/{}", "/sRGB", "/xmp",
    "/[0]xmp", "/[1]xmp", "/xmp/x", "/tEXt", "/tEXt/{str=Software}", "/Keyword", "/TextEntry", "/Left", "/TableEntry", "/{uint=0}",
    "/[x]none", "/{ushort=1}", "/{ushort=2}", "/{ushort=3}", "/{ushort=8}", "/{ushort=10}", "/{ulong=1}", "/{char=1}", "/{short=-1}", "/{int=65536}", "/{int=-1}", "/{long=70000}", "/{str=xmp}", "/{str=1}", "/{wstr=1}", "/1", "/{float=1.5}", "/{guid=BB5ACC38-F216-4CEC-A6C5-5F6E739763A9}",
};
static const char *const parents[] = {"/sRGB", "/tEXt", "/iTXt", "/iTXt/xmp", "/unknown", "/app0", "/com", "/luminance", "/imgdesc", "/logscrdesc", "/appext"};

void entry(void) {
    DWORD i, k, n, whole, at = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    for (i = 0; i < 3; i++) {
        void *decoder = decoder_of(small + at, files[i].size), *frame, *reader, *inner;
        at += files[i].size;
        CALL2(decoder, DECODER_FRAME, 0, &frame);
        for (whole = 0; whole < 2; whole++) {
            reader = NULL;
            put(files[i].name);
            put(whole ? " whole\r\n" : "\r\n");
            if (CALL1(whole ? decoder : frame, whole ? DECODER_METADATA : FRAME_METADATA, &reader) != 0) {
                continue;
            }
            for (k = 0; k < sizeof spelled / sizeof *spelled; k++) {
                inner = asked(reader, spelled[k], 0);
                if (inner != NULL) {
                    RELEASE(inner);
                }
            }
            for (n = 0; n < sizeof parents / sizeof *parents; n++) {
                inner = asked(reader, parents[n], 0);
                for (k = 0; inner != NULL && k < sizeof nested / sizeof *nested; k++) {
                    void *deep = asked(inner, nested[k], 1);
                    if (deep != NULL) {
                        RELEASE(deep);
                    }
                }
                if (inner != NULL) {
                    RELEASE(inner);
                }
            }
            RELEASE(reader);
        }
        RELEASE(frame);
        RELEASE(decoder);
    }
    RELEASE(wic);
    ExitProcess(42);
}
