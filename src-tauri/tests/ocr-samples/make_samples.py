"""Generate synthetic OCR samples (screen-like text, various sizes / themes) with ground truth.

Run: python -I make_samples.py   (writes <name>.png + <name>.txt next to this file)
"""
import os
from PIL import Image, ImageDraw, ImageFont

HERE = os.path.dirname(os.path.abspath(__file__))
FONTS = r"C:\Windows\Fonts"

TEXTS = {
    "zh": ["文件搜索现在支持拼音首字母和缩写联想，", "例如输入 hoi 可以找到 Hearts of Iron IV。"],
    "zh2": ["月之领主现在会在血月之后的第二天晚上降临，", "击败拜月教邪教徒和四根天界柱后才能召唤。"],
    "en": ["Summons the impending doom. Can only be used", "after defeating the Lunatic Cultist and all four pillars."],
    "code": ["error[E0716]: temporary value dropped while borrowed", "  --> src/ocr/mod.rs:163:21 consider using a let binding"],
}
THEMES = {"dark": ((30, 30, 34), (225, 225, 230)), "light": ((255, 255, 255), (30, 30, 30)), "game": ((12, 14, 32), (232, 228, 208))}


def render(name, lines, font_file, size, theme):
    bg, fg = THEMES[theme]
    font = ImageFont.truetype(os.path.join(FONTS, font_file), size)
    line_h = int(size * 1.6)
    w = max(int(font.getlength(l)) for l in lines) + 24
    h = line_h * len(lines) + 16
    img = Image.new("RGB", (w, h), bg)
    d = ImageDraw.Draw(img)
    for i, l in enumerate(lines):
        d.text((12, 8 + i * line_h), l, font=font, fill=fg)
    img.save(os.path.join(HERE, f"{name}.png"))
    with open(os.path.join(HERE, f"{name}.txt"), "w", encoding="utf-8") as f:
        f.write("".join(lines))


for size in (13, 16, 20):
    render(f"syn-zh-dark-{size}", TEXTS["zh"], "msyh.ttc", size, "dark")
    render(f"syn-zh2-light-{size}", TEXTS["zh2"], "msyh.ttc", size, "light")
    render(f"syn-en-game-{size}", TEXTS["en"], "segoeui.ttf", size, "game")
    render(f"syn-code-dark-{size}", TEXTS["code"], "consola.ttf", size, "dark")
print("ok")
