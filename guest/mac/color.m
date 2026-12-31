// The colour dialog the way an application uses it: a button shows the shared panel with the window's
// colour, and changeColor: gives the window the colour chosen. Declares what it uses; needs no SDK header.
typedef struct { double x, y, width, height; } NSRect;
@class NSString, NSColor;
__attribute__((objc_root_class))
@interface NSObject {
    Class isa;
}
+ (instancetype)alloc;
- (instancetype)init;
@end
@interface NSColor : NSObject
+ (NSColor *)redColor;
- (double)redComponent;
- (double)greenComponent;
- (double)blueComponent;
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
@interface NSApplication : NSObject
+ (NSApplication *)sharedApplication;
- (void)run;
- (void)terminate:(id)sender;
@end
extern NSApplication *NSApp;
@interface NSWindow : NSObject
- (instancetype)initWithContentRect:(NSRect)rect styleMask:(unsigned long)style backing:(unsigned long)backing defer:(signed char)flag;
- (NSView *)contentView;
- (void)setTitle:(NSString *)title;
- (void)setIsVisible:(signed char)flag;
- (void)makeMainWindow;
- (NSColor *)backgroundColor;
- (void)setBackgroundColor:(NSColor *)color;
@end
@interface NSColorPanel : NSWindow
+ (NSColorPanel *)sharedColorPanel;
+ (signed char)sharedColorPanelExists;
- (NSColor *)color;
- (void)setColor:(NSColor *)color;
@end
int printf(const char *, ...);
int fflush(void *);
#define say(...) (printf(__VA_ARGS__), fflush(0))

@interface Window : NSWindow
@end
@implementation Window
- (instancetype)init {
    [super initWithContentRect:(NSRect){100, 100, 300, 300} styleMask:15 backing:2 defer:0];
    NSButton *button = [[NSButton alloc] initWithFrame:(NSRect){10, 265, 100, 32}];
    [button setTitle:(NSString *)@"Color..."];
    [button setTarget:self];
    [button setAction:@selector(choose:)];
    [[self contentView] addSubview:button];
    [self setTitle:(NSString *)@"ColorDialog example"];
    [self setIsVisible:1];
    return self;
}
- (void)choose:(id)sender {
    NSColorPanel *panel = [NSColorPanel sharedColorPanel];
    [panel setIsVisible:1];
    [panel setColor:[self backgroundColor]];
    say("exists %d kept %d\n", [NSColorPanel sharedColorPanelExists], [panel color] == [self backgroundColor]);
}
- (void)changeColor:(id)sender {
    NSColor *color = [(NSColorPanel *)sender color];
    [self setBackgroundColor:color];
    say("changeColor %d %g %g %g\n", sender == [NSColorPanel sharedColorPanel], [color redComponent],
        [color greenComponent], [color blueComponent]);
}
@end

int main(void) {
    [NSApplication sharedApplication];
    [[[Window alloc] init] makeMainWindow];
    [NSApp run];
}
