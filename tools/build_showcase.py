"""Bundles design/showcase into one self-contained HTML (fonts inlined) for GitHub Pages and previews."""
import base64, pathlib, sys
root = pathlib.Path(__file__).resolve().parents[1]
sc = root / "design/showcase"; fonts = root / "design/fonts"
faces = [("HivePixel", "HivePixel.woff", 400), ("HivePixel Italic", "HivePixel-Italic.woff", 400), ("Noto Sans", "NotoSans-Regular.woff", 400), ("Noto Sans", "NotoSans-Bold.woff", 700), ("Noto Sans Mono", "NotoSansMono-Regular.woff", 400)]
css_fonts = "".join(f"@font-face{{font-family:'{n}';src:url(data:font/woff;base64,{base64.b64encode((fonts/f).read_bytes()).decode()}) format('woff');font-weight:{w};font-display:block}}" for n, f, w in faces)
# Noto Sans has no 600 file here; map 600 to bold so semibold text does not fall back to a system face.
css_fonts += f"@font-face{{font-family:'Noto Sans';src:url(data:font/woff;base64,{base64.b64encode((fonts/'NotoSans-Bold.woff').read_bytes()).decode()}) format('woff');font-weight:500 600;font-display:block}}"
css = (sc/"styles.css").read_text().replace("/*FONTS*/", css_fonts)
js = "\n".join((sc/f).read_text() for f in ["pixel.js", "screens.js", "main.js"])
html = (sc/"index.template.html").read_text().replace("/*CSS*/", css).replace("/*JS*/", js)
for out in sys.argv[1:] or [str(root/"site/index.html")]:
    p = pathlib.Path(out); p.parent.mkdir(parents=True, exist_ok=True); p.write_text(html); print("wrote", p, len(html)//1024, "KB")
