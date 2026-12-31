// The font dialog the way an application uses it: a button records the label's font and shows the
// shared panel, and changeFont: gives the label the manager's selected font. Declares what it uses;
// needs no SDK header.
typedef struct { double x, y, width, height; } NSRect;
@class NSString;
__attribute__((objc_root_class))
@interface NSObject {
    Class isa;
}
+ (instancetype)alloc;
- (instancetype)init;
@end
@interface NSColor : NSObject
@end
@interface NSFont : NSObject
+ (NSFont *)fontWithName:(NSString *)name size:(double)size;
- (NSString *)fontName;
@end
@interface NSString : NSObject
- (const char *)UTF8String;
@end
@interface NSView : NSObject
- (void)addSubview:(NSView *)view;
@end
@interface NSButton : NSView
- (instancetype)initWithFrame:(NSRect)frame;
- (void)setTitle:(NSString *)title;
- (void)setTarget:(id)target;
- (void)setAction:(SEL)action;
@end
@interface NSTextField : NSView
- (instancetype)initWithFrame:(NSRect)frame;
- (NSFont *)font;
- (void)setFont:(NSFont *)font;
- (NSColor *)textColor;
- (void)setTextColor:(NSColor *)color;
@end
@interface NSApplication : NSObject
+ (NSApplication *)sharedApplication;
- (void)run;
@end
extern NSApplication *NSApp;
@interface NSWindow : NSObject
- (instancetype)initWithContentRect:(NSRect)rect styleMask:(unsigned long)style backing:(unsigned long)backing defer:(signed char)flag;
- (NSView *)contentView;
- (void)setIsVisible:(signed char)flag;
- (void)makeMainWindow;
@end
@interface NSColorPanel : NSWindow
+ (NSColorPanel *)sharedColorPanel;
- (NSColor *)color;
- (void)setColor:(NSColor *)color;
@end
@interface NSFontManager : NSObject
+ (NSFontManager *)sharedFontManager;
- (void)setSelectedFont:(NSFont *)font isMultiple:(signed char)flag;
- (NSFont *)selectedFont;
- (NSFont *)convertFont:(NSFont *)font;
- (void)orderFrontFontPanel:(id)sender;
@end
int printf(const char *, ...);
int fflush(void *);
#define say(...) (printf(__VA_ARGS__), fflush(0))

@interface Window : NSWindow {
    NSTextField *label;
}
@end
@implementation Window
- (instancetype)init {
    [super initWithContentRect:(NSRect){100, 100, 400, 400} styleMask:15 backing:2 defer:0];
    NSButton *button = [[NSButton alloc] initWithFrame:(NSRect){10, 365, 100, 32}];
    [button setTitle:(NSString *)@"Font..."];
    [button setTarget:self];
    [button setAction:@selector(choose:)];
    label = [[NSTextField alloc] initWithFrame:(NSRect){10, 10, 380, 345}];
    [[self contentView] addSubview:button];
    [[self contentView] addSubview:label];
    [self setIsVisible:1];
    return self;
}
- (void)choose:(id)sender {
    [[NSColorPanel sharedColorPanel] setColor:[label textColor]];
    [[NSFontManager sharedFontManager] setSelectedFont:[label font] isMultiple:0];
    [[NSFontManager sharedFontManager] orderFrontFontPanel:self];
}
- (void)changeFont:(id)sender {
    NSFontManager *manager = [NSFontManager sharedFontManager];
    say("changeFont %d selected %s picked %s\n", sender == manager, [[[manager selectedFont] fontName] UTF8String],
        [[[manager convertFont:[label font]] fontName] UTF8String]);
    [label setFont:[manager selectedFont]];
    [label setTextColor:[[NSColorPanel sharedColorPanel] color]];
}
@end

int main(void) {
    [NSApplication sharedApplication];
    [[[Window alloc] init] makeMainWindow];
    [NSApp run];
}
