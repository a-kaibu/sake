// What +fontWithName:size: and -convertFont:toHaveTrait: make of Arial, and what
// +colorWithRed:green:blue:alpha: answers. Declares what it uses; needs no SDK header.
typedef struct {
    double x, y, width, height;
} NSRect;
typedef double CGFloat;
typedef long NSInteger;
typedef unsigned long NSUInteger;
typedef signed char BOOL;
__attribute__((objc_root_class))
@interface NSObject {
    Class isa;
}
+ (instancetype)alloc;
- (instancetype)init;
@end
@interface NSString : NSObject
- (const char *)UTF8String;
@end
@interface NSFont : NSObject
+ (NSFont *)fontWithName:(NSString *)name size:(CGFloat)size;
- (NSString *)fontName;
- (NSString *)familyName;
- (CGFloat)pointSize;
@end
@interface NSFontManager : NSObject
+ (NSFontManager *)sharedFontManager;
- (NSFont *)convertFont:(NSFont *)font toHaveTrait:(NSUInteger)trait;
- (NSUInteger)traitsOfFont:(NSFont *)font;
@end
@interface NSColor : NSObject
+ (NSColor *)colorWithSRGBRed:(CGFloat)red green:(CGFloat)green blue:(CGFloat)blue alpha:(CGFloat)alpha;
- (CGFloat)redComponent;
- (CGFloat)greenComponent;
- (CGFloat)blueComponent;
- (CGFloat)alphaComponent;
+ (NSColor *)colorWithRed:(CGFloat)red green:(CGFloat)green blue:(CGFloat)blue alpha:(CGFloat)alpha;
@end
@interface NSTextField : NSObject
- (instancetype)initWithFrame:(NSRect)frame;
+ (instancetype)labelWithString:(NSString *)string;
- (NSFont *)font;
- (void)setFont:(NSFont *)font;
- (NSColor *)textColor;
- (void)setTextColor:(NSColor *)color;
@end
@interface NSButton : NSObject
- (instancetype)initWithFrame:(NSRect)frame;
- (NSFont *)font;
@end
@interface NSApplication : NSObject
+ (NSApplication *)sharedApplication;
@end

int printf(const char *, ...);

static void show(const char *step, NSFont *font) {
    if (font == 0) {
        printf("%s: nil\n", step);
        return;
    }
    printf("%s: name [%s] family [%s] size %g traits %lx\n", step, [[font fontName] UTF8String], [[font familyName] UTF8String], [font pointSize], [[NSFontManager sharedFontManager] traitsOfFont:font]);
}

static void converted(NSFont *font) {
    NSFontManager *manager = [NSFontManager sharedFontManager];
    NSFont *bold = [manager convertFont:font toHaveTrait:2];
    show(" bold", bold);
    show(" italic", [manager convertFont:font toHaveTrait:1]);
    show(" bold italic", [manager convertFont:bold toHaveTrait:1]);
    show(" bold again", [manager convertFont:bold toHaveTrait:2]);
}

static void color(const char *step, NSColor *made) {
    printf("%s: %.17g %.17g %.17g %.17g\n", step, [made redComponent], [made greenComponent],
           [made blueComponent], [made alphaComponent]);
}

int main(void) {
    [NSApplication sharedApplication];
    static const char *names[] = {"Arial", "ArialMT", "Arial-BoldMT", "Arial-ItalicMT", "Arial-BoldItalicMT"};
    NSString *asked[] = {@"Arial", @"ArialMT", @"Arial-BoldMT", @"Arial-ItalicMT", @"Arial-BoldItalicMT"};
    for (int at = 0; at < 5; at++) {
        NSFont *font = [NSFont fontWithName:asked[at] size:64];
        printf("%s\n", names[at]);
        show(" made", font);
        if (font != 0) {
            converted(font);
        }
    }
    NSColor *red = [NSColor colorWithRed:0.117 green:0.565 blue:1.0 alpha:1.0];
    NSColor *srgb = [NSColor colorWithSRGBRed:0.117 green:0.565 blue:1.0 alpha:1.0];
    color("red green blue", red);
    color("srgb", srgb);
    color("past the ends", [NSColor colorWithRed:-0.5 green:2 blue:0.5 alpha:1.5]);
    color("srgb past the ends", [NSColor colorWithSRGBRed:-0.5 green:2 blue:0.5 alpha:1.5]);
    return 0;
}
