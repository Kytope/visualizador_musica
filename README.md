# Visualizador de música (Rust + WebAssembly)

Cubos que vuelan hacia la cámara (uno por banda), muros que laten y líneas de espectro en
las esquinas.

- **Color:** rojo = graves, verde = medios, azul = agudos. Cada zona se compara con su
  propio promedio de los últimos segundos, así que manda la que sube más de lo normal.
  El volumen decide el brillo, y el blanco queda para el destello de los golpes fuertes.
- **Profundidad:** cada objeto muestra el color que sonaba hace un instante, más viejo
  cuanto más lejos; los cambios recorren el túnel hacia el fondo.
- **Bombo:** empuja la cámara y lanza un anillo de luz por los muros.
- **Caja:** inclina la cámara, alternando de lado.
- **Platillos:** sueltan chispas.
- **Calma y clímax:** en lo más tranquilo de la canción todo va más lento y la cámara se
  mece; en lo más intenso el túnel acelera y se curva.
- **Título:** el nombre de la canción cruza el túnel al empezar (`Artista - Canción.mp3`
  se muestra en dos líneas).

Teclas: espacio = pausa, ←/→ = canción, ↑/↓ = volumen, M = silencio, L = lista,
F = pantalla completa.

Está hecho con:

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
| `src/audio.rs` | FFT estilo Minim, puntajes scoreLow / scoreMid / scoreHi / scoreGlobal detección de bombo, caja y platillos, ánimo y color |
| `src/escena.rs` | Traducción de `draw()`, `Cube` y `Mur` del sketch, color por profundidad y onda de choque |
| `web/index.html` | Página + panel (abrir archivo, micrófono, pausa, barra) |
| `web/audio.js` | Reproducción, lista de `music/` y plugin que entrega las muestras a Rust |
| `web/gl.js` | Loader JS de miniquad 0.4.11 (copiado del crate; actualizar si cambias de versión) |
| `armar_sitio.py` | Arma `dist/` = `web/` + wasm + `music/` + `music/lista.json` |

## Desarrollo

```powershell
cargo test                # FFT, golpes y color
cargo run                 # ventana de escritorio con señal sintética (sin audio real)
.\build_web.ps1           # compila a wasm y arma dist/
python -m http.server 8000 -d dist  # abrir http://localhost:8000
```
