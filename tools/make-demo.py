# Renders docs/demo.gif: an animated illustration of EarSwap's flow, drawn from the app's
# real icons and notification texts (not a screen recording).
# Needs Python 3 + Pillow:  python tools/make-demo.py
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "docs" / "demo.gif"
S = 2  # supersampling
W, H = 760, 430
FONTS = Path("C:/Windows/Fonts")


def font(bold, size):
    return ImageFont.truetype(str(FONTS / ("segoeuib.ttf" if bold else "segoeui.ttf")), size * S)


def tray_icon(name, px):
    ico = Image.open(ROOT / "assets" / name)
    ico.size = max(ico.info["sizes"])
    return ico.convert("RGBA").resize((px * S, px * S), Image.LANCZOS)


ICON_ON, ICON_OFF = tray_icon("icon-on.ico", 22), tray_icon("icon-off.ico", 22)
TOAST_ICON = tray_icon("icon-on.ico", 18)
LOGO = Image.open(ROOT / "assets" / "logo.png").convert("RGBA").resize((26 * S, 26 * S), Image.LANCZOS)

CAPTION_H, TASKBAR_H = 46, 46
TRAY = (W - 118, H - TASKBAR_H // 2)  # centre of the EarSwap tray icon


def r(box):
    return [v * S for v in box]


def frame(caption, icon="off", playing=True, progress=0.3, toast=None, tooltip=None, keys=False, hover=False):
    im = Image.new("RGB", (W * S, H * S))
    d = ImageDraw.Draw(im)
    # wallpaper
    for y in range(H * S):
        t = y / (H * S)
        d.line([(0, y), (W * S, y)], fill=(int(28 + 40 * t), int(64 + 50 * t), int(120 + 60 * t)))
    # caption band
    d.rectangle(r((0, 0, W, CAPTION_H)), fill=(17, 24, 39))
    im.paste(LOGO, (12 * S, 10 * S), LOGO)
    d.text((48 * S, 23 * S), caption, font=font(True, 17), fill="white", anchor="lm")
    # video player window
    x0, y0, x1, y1 = 40, CAPTION_H + 28, 430, H - TASKBAR_H - 40
    d.rounded_rectangle(r((x0 + 3, y0 + 5, x1 + 3, y1 + 5)), 10 * S, fill=(10, 20, 40))
    d.rounded_rectangle(r((x0, y0, x1, y1)), 10 * S, fill=(32, 32, 36))
    d.text((r((x0 + 14,))[0], (y0 + 16) * S), "Video", font=font(False, 13), fill=(200, 200, 205), anchor="lm")
    d.rectangle(r((x0 + 10, y0 + 32, x1 - 10, y1 - 34)), fill=(12, 12, 14))
    cx, cy = (x0 + x1) // 2, (y0 + 32 + y1 - 34) // 2
    if playing:
        for i, h in enumerate((18, 30, 22, 36, 26, 14, 28)):
            bx = cx - 52 + i * 15
            d.rounded_rectangle(r((bx, cy - h / 2, bx + 8, cy + h / 2)), 3 * S, fill=(96, 165, 250))
    else:
        d.ellipse(r((cx - 28, cy - 38, cx + 28, cy + 18)), fill=(60, 60, 66))
        d.polygon(r((cx - 8, cy - 24, cx + 14, cy - 10, cx - 8, cy + 4)), fill="white")
        d.text((cx * S, (cy + 36) * S), "Paused", font=font(True, 14), fill=(200, 200, 205), anchor="mm")
    by = y1 - 18
    d.rounded_rectangle(r((x0 + 44, by - 2, x1 - 14, by + 2)), 2 * S, fill=(80, 80, 86))
    d.rounded_rectangle(r((x0 + 44, by - 2, x0 + 44 + (x1 - x0 - 58) * progress, by + 2)), 2 * S, fill=(96, 165, 250))
    if playing:  # pause glyph = it's playing
        d.rectangle(r((x0 + 16, by - 7, x0 + 20, by + 7)), fill="white")
        d.rectangle(r((x0 + 25, by - 7, x0 + 29, by + 7)), fill="white")
    else:
        d.polygon(r((x0 + 16, by - 8, x0 + 30, by, x0 + 16, by + 8)), fill="white")
    # taskbar
    d.rectangle(r((0, H - TASKBAR_H, W, H)), fill=(32, 32, 36))
    d.line(r((0, H - TASKBAR_H, W, H - TASKBAR_H)), fill=(60, 60, 66), width=S)
    tx, ty = TRAY
    if hover:
        d.rounded_rectangle(r((tx - 17, ty - 17, tx + 17, ty + 17)), 5 * S, fill=(58, 58, 64))
    if icon != "blank":
        ic = ICON_ON if icon == "on" else ICON_OFF
        im.paste(ic, ((tx - 11) * S, (ty - 11) * S), ic)
    d.text(((W - 56) * S, ty * S), "10:42", font=font(False, 13), fill="white", anchor="mm")
    # keys
    if keys:
        kx, ky = 470, H - TASKBAR_H - 100
        for k in ("Ctrl", "Alt", "A"):
            w = 30 + 10 * len(k)
            d.rounded_rectangle(r((kx + 2, ky + 4, kx + w + 2, ky + 46)), 8 * S, fill=(10, 20, 40))
            d.rounded_rectangle(r((kx, ky, kx + w, ky + 42)), 8 * S, fill=(245, 245, 247), outline=(190, 190, 196), width=S)
            d.text(((kx + w / 2) * S, (ky + 21) * S), k, font=font(True, 17), fill=(30, 30, 34), anchor="mm")
            kx += w + 10
    # toast
    if toast:
        title, body = toast
        tw, th = 300, 96 + 20 * body.count("\n")
        x, y = W - tw - 14, H - TASKBAR_H - th - 14
        d.rounded_rectangle(r((x + 2, y + 4, x + tw + 2, y + th + 4)), 10 * S, fill=(10, 20, 40))
        d.rounded_rectangle(r((x, y, x + tw, y + th)), 10 * S, fill=(44, 44, 48), outline=(70, 70, 76), width=S)
        im.paste(TOAST_ICON, ((x + 14) * S, (y + 12) * S), TOAST_ICON)
        d.text(((x + 40) * S, (y + 21) * S), "EarSwap", font=font(False, 12), fill=(200, 200, 205), anchor="lm")
        d.text(((x + 14) * S, (y + 48) * S), title, font=font(True, 14), fill="white", anchor="lm")
        d.multiline_text(((x + 14) * S, (y + 62) * S), body, font=font(False, 13), fill=(220, 220, 225), spacing=3 * S)
    # tooltip
    if tooltip:
        f = font(False, 13)
        lines = tooltip.split("\n")
        tw = max(d.textlength(t, font=f) for t in lines) / S + 20
        th = 22 * len(lines) + 10
        x, y = min(tx - tw / 2, W - tw - 8), ty - 26 - th
        d.rounded_rectangle(r((x, y, x + tw, y + th)), 6 * S, fill=(44, 44, 48), outline=(80, 80, 86), width=S)
        for i, t in enumerate(lines):
            d.text(((x + 10) * S, (y + 16 + 22 * i) * S), t, font=f, fill="white", anchor="lm")
    return im.resize((W, H), Image.LANCZOS)


F = []  # (image, ms)


def add(ms, **kw):
    F.append((frame(**kw), ms))


c1 = "Press Ctrl+Alt+A to bring your AirPods from the iPhone"
add(1400, caption=c1, playing=False, progress=0.3)
add(900, caption=c1, playing=False, progress=0.3, keys=True)
connecting = ("Connecting AirPods…", "This usually takes about 10 seconds.")
for i in range(6):
    add(380, caption=c1, playing=False, progress=0.3, icon="on" if i % 2 else "off", toast=connecting)
c2 = "Sound moves to the AirPods; what EarSwap paused resumes"
for i in range(10):
    add(300, caption=c2, icon="on", progress=0.3 + i * 0.008, toast=("AirPods connected to this PC", "Sound on the AirPods."))
c3 = "Battery of each bud and the case in the tray"
tip = "AirPods: on this PC\nL 80% · R 80% · Case 60%\nCtrl+Alt+A"
for i in range(8):
    add(300, caption=c3, icon="on", progress=0.38 + i * 0.008, hover=True, tooltip=tip)
c4 = "Take a bud out: playback pauses"
add(2000, caption=c4, icon="on", playing=False, progress=0.45)
c5 = "Put it back: it resumes"
for i in range(6):
    add(300, caption=c5, icon="on", progress=0.45 + i * 0.008)
c6 = "Press Ctrl+Alt+A again to hand them back to the iPhone"
add(900, caption=c6, icon="on", progress=0.5, keys=True)
add(2600, caption=c6, playing=False, progress=0.5,
    toast=("AirPods released", "Paused what was playing. PC sound now\non Speakers. Press play on your iPhone,\nor pick them in its Control Center."))

OUT.parent.mkdir(exist_ok=True)
imgs = [im.quantize(colors=128, method=Image.Quantize.MEDIANCUT, dither=Image.Dither.NONE) for im, _ in F]
imgs[0].save(OUT, save_all=True, append_images=imgs[1:], duration=[ms for _, ms in F], loop=0, optimize=True, disposal=1)
print(f"Written {OUT} ({OUT.stat().st_size // 1024} KB, {len(F)} frames, {sum(ms for _, ms in F) / 1000:.1f} s)")
