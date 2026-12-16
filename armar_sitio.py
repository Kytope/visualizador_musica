"""Arma el sitio estático en dist/ (lo usan build_web.ps1 y GitHub Actions).

Copia web/, el .wasm compilado y la carpeta music/, y genera
music/lista.json con las canciones encontradas para que la página las liste.
"""
import hashlib
import json
import shutil
from pathlib import Path

RAIZ = Path(__file__).resolve().parent
DIST = RAIZ / "dist"
WASM = RAIZ / "target/wasm32-unknown-unknown/release/visualizador_musica.wasm"
EXTENSIONES = {".mp3", ".ogg", ".oga", ".opus", ".wav", ".m4a", ".aac", ".flac", ".webm"}

if not WASM.exists():
    raise SystemExit("Falta el .wasm: corre primero cargo build --release --target wasm32-unknown-unknown")

shutil.rmtree(DIST, ignore_errors=True)
shutil.copytree(RAIZ / "web", DIST)
shutil.copy2(WASM, DIST / WASM.name)

musica = DIST / "music"
musica.mkdir(exist_ok=True)
canciones = []
origen = RAIZ / "music"
if origen.is_dir():
    for f in sorted(origen.iterdir(), key=lambda p: p.name.lower()):
        if f.is_file() and f.suffix.lower() in EXTENSIONES:
            shutil.copy2(f, musica / f.name)
            canciones.append(f.name)
(musica / "lista.json").write_text(json.dumps(canciones, ensure_ascii=False, indent=1), encoding="utf-8")

# Huella del contenido en cada referencia (audio.js?v=...): GitHub Pages deja
# que el navegador guarde los archivos 10 min, y sin esto podía mezclar un
# index.html nuevo con un audio.js o un .wasm viejos y romper la página.
indice = DIST / "index.html"
html = indice.read_text(encoding="utf-8")
for archivo in ["gl.js", "audio.js", WASM.name, "icono.svg", "icono-32.png", "icono-180.png"]:
    huella = hashlib.sha256((DIST / archivo).read_bytes()).hexdigest()[:10]
    for comilla in ('"', "'"):
        viejo = f"{comilla}{archivo}{comilla}"
        assert viejo in html or comilla == "'", f"index.html no referencia {archivo}"
        html = html.replace(viejo, f"{comilla}{archivo}?v={huella}{comilla}")
indice.write_text(html, encoding="utf-8")

print(f"dist/ listo con {len(canciones)} cancion(es) de music/")
