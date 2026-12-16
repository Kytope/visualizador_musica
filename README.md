# Visualizador de música (Rust + WebAssembly)

Cubos que vuelan hacia la cámara (uno por banda), muros que laten y líneas de espectro en
las esquinas. El color es una mezcla RGB que satura: rojo = graves,
verde = medios, azul = agudos; con los tres a la vez se ve blanco.

- **Render:** [macroquad](https://macroquad.rs) compilado a `wasm32-unknown-unknown`,
  en las coordenadas y con la cámara por defecto de Processing, así las constantes
  del sketch valen tal cual.
- **Audio:** el navegador reproduce y entrega las últimas 1024 muestras
  (`viz_muestras`); la FFT se calcula en Rust igual que Minim (ventana
  rectangular, magnitud sin normalizar).

## Tu música: carpeta `music/`

Pon tus canciones (`.mp3`, `.ogg`, `.wav`, `.m4a`, `.flac`, `.opus`...) en
`music/`. Al armar el sitio se genera `music/lista.json` y la página muestra la
lista; al terminar una canción pasa a la siguiente (←/→ cambian de pista).
También se puede abrir o arrastrar un archivo suelto, o usar el micrófono.

> El sitio de GitHub Pages es público: cualquiera podrá escuchar y descargar
> lo que subas a `music/`. GitHub rechaza archivos de más de 100 MB.

## Estructura

| Archivo | Qué hace |
| --- | --- |
| `src/audio.rs` | FFT estilo Minim y puntajes scoreLow / scoreMid / scoreHi / scoreGlobal |
| `src/escena.rs` | Traducción de `draw()`, `Cube` y `Mur` del sketch |
| `web/index.html` | Página + panel (abrir archivo, micrófono, pausa, barra) |
| `web/audio.js` | Reproducción, lista de `music/` y plugin que entrega las muestras a Rust |
| `web/gl.js` | Loader JS de miniquad 0.4.11 (copiado del crate; actualizar si cambias de versión) |
| `armar_sitio.py` | Arma `dist/` = `web/` + wasm + `music/` + `music/lista.json` |

## Desarrollo

```powershell
cargo run                 # ventana de escritorio con señal sintética (sin audio real)
.\build_web.ps1           # compila a wasm y arma dist/
python -m http.server 8000 -d dist  # abrir http://localhost:8000
```
