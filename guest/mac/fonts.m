// The font a field starts with and what +fontWithName:size: and -convertFont:toHaveTrait: make of
// it, and what a color made from components answers. Declares what it uses; needs no SDK header.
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

int main(void) {
    [NSApplication sharedApplication];
    NSTextField *field = [[NSTextField alloc] initWithFrame:(NSRect){0, 0, 290, 100}];
    show("field", [field font]);
    show("label", [[NSTextField labelWithString:@"x"] font]);
    show("button", [[[NSButton alloc] initWithFrame:(NSRect){0, 0, 90, 25}] font]);
    NSFont *named = [NSFont fontWithName:[[field font] fontName] size:45];
    show("named", named);
    converted(named);
    static NSString *const names[] = {@"Helvetica", @"Times New Roman", @"Menlo-Regular", @"Courier"};
    for (int at = 0; at < 4; at++) {
        printf("%s\n", [names[at] UTF8String]);
        NSFont *font = [NSFont fontWithName:names[at] size:12];
        show(" made", font);
        if (font != 0) {
            converted(font);
        }
    }
    [field setFont:named];
    printf("set font same %d\n", [field font] == named);
    printf("text color set %d\n", [field textColor] != 0);
    NSColor *color = [NSColor colorWithSRGBRed:0.0 green:0.5 blue:0.25 alpha:1.0];
    [field setTextColor:color];
    printf("color same %d: %g %g %g %g\n", [field textColor] == color, [color redComponent], [color greenComponent], [color blueComponent], [color alphaComponent]);
    return 0;
}
