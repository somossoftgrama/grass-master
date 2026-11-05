"""Drive the standalone editor in Xvfb with XTest (real X input events) and capture screenshots.

usage: drive.py OUT_PREFIX
Scenario: drag the TRIM knob up, scroll over LF GAIN, double click to reset it, click the EQ ON toggle,
click BASS CUT, drag the Glue THRESH knob down. A screenshot is taken before and after.
"""
import ctypes, os, subprocess, sys, time

OUT = sys.argv[1]
x11 = ctypes.CDLL("libX11.so.6")
xt = ctypes.CDLL("libXtst.so.6")
x11.XOpenDisplay.restype = ctypes.c_void_p
x11.XOpenDisplay.argtypes = [ctypes.c_char_p]
d = x11.XOpenDisplay(os.environ["DISPLAY"].encode())
assert d, "no display"
D = ctypes.c_void_p(d)


def move(x, y):
    xt.XTestFakeMotionEvent(D, -1, int(x), int(y), 0)
    x11.XFlush(D)
    time.sleep(0.06)


def button(b, down):
    xt.XTestFakeButtonEvent(D, b, 1 if down else 0, 0)
    x11.XFlush(D)
    time.sleep(0.06)


def shot(name):
    subprocess.run(["ffmpeg", "-loglevel", "error", "-y", "-f", "x11grab", "-draw_mouse", "0", "-video_size", "1280x720",
                    "-i", os.environ["DISPLAY"], "-frames:v", "1", f"{OUT}_{name}.png"], check=True)


def drag(x, y, dy, steps=12):
    move(x, y)
    button(1, True)
    for i in range(1, steps + 1):
        move(x, y + dy * i / steps)
    button(1, False)


def click(x, y):
    move(x, y)
    button(1, True)
    button(1, False)


def double_click(x, y):
    click(x, y)
    time.sleep(0.05)
    click(x, y)


def scroll(x, y, up, n=3):
    move(x, y)
    for _ in range(n):
        button(4 if up else 5, True)
        button(4 if up else 5, False)


# window origin is (0,0); knob centers: cell origin + (33, 34)
LEFT, TOP = 10, 40
CW, CH, PAD, TH = 66, 96, 8, 22
def cellc(px, py, col, row):
    return (px + PAD + col * CW + CW / 2, py + TH + 4 + row * CH + 34)

IN_X, IN_Y = LEFT, TOP
EQ_X = LEFT + CW + 2 * PAD + 8
GL_X = EQ_X + 4 * CW + 2 * PAD + 8

time.sleep(1.0)
shot("before")
x, y = cellc(IN_X, IN_Y, 0, 0)           # TRIM: drag up 40 px
drag(x, y, -40)
x, y = cellc(EQ_X, IN_Y, 0, 0)           # LF GAIN: scroll up 3 notches
scroll(x, y, True, 3)
x, y = cellc(EQ_X, IN_Y, 1, 0)           # LMF GAIN: drag up then double click to reset
drag(x, y, -30)
double_click(x, y)
x, y = cellc(GL_X, IN_Y, 0, 0)           # THRESH: drag down 30 px
drag(x, y, 30)
click(IN_X + CW / 2 + PAD, IN_Y + TH + 4 + 2 * CH + 34 - 4)   # BASS CUT toggle
click(EQ_X + 4 * CW + 2 * PAD - 30, IN_Y + 11)                # EQ ON toggle (title bar)
time.sleep(0.5)
shot("after")
print("done")
