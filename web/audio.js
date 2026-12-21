// Puente de audio: el navegador decodifica y reproduce (Web Audio API) y Rust
// lee las últimas 1024 muestras cada frame mediante `viz_muestras`; la FFT
// (igual a la de Minim) se calcula en Rust.
//
// Grafo:  <audio> ─┐
//                  ├─> volumen ─┬─> analizador (lo que ve Rust)
//         micro  ──┘            └─> salida ─> parlantes   (salida = 0 con el micrófono)
"use strict";

const N_MUESTRAS = 1024;

const viz = {
  ctx: null,
  analizador: null,
  volumen: null,
  salida: null,
  elemento: null,
  fuenteMic: null,
  streamMic: null,
  url: null,
  carga: 0,          // para descartar descargas viejas si se cambia de pista rápido
  arrastrandoBarra: false,
  silenciado: false,
  lista: [],         // nombres de archivo en music/
  actual: -1,        // índice en la lista, -1 si es un archivo suelto
  colorMezcla: 0,    // 0xRRGGBB que Rust está dibujando
  colorPintado: -1,
  tituloNuevo: null, // imagen RGBA que Rust todavía no recogió
};

const $ = (id) => document.getElementById(id);
const ui = {
  panel: $("panel"),
  archivo: $("archivo"),
  mic: $("mic"),
  titulo: $("titulo"),
  pausa: $("pausa"),
  anterior: $("anterior"),
  siguiente: $("siguiente"),
  barra: $("barra"),
  tiempo: $("tiempo"),
  volumen: $("volumen"),
  silencio: $("silencio"),
  pantalla: $("pantalla"),
  verLista: $("ver-lista"),
  listaPanel: $("lista-panel"),
  lista: $("lista"),
  listaCuenta: $("lista-cuenta"),
};

function asegurarContexto() {
  if (!viz.ctx) {
    viz.ctx = new (window.AudioContext || window.webkitAudioContext)();
    viz.analizador = viz.ctx.createAnalyser();
    viz.analizador.fftSize = N_MUESTRAS;
    viz.volumen = viz.ctx.createGain();
    viz.salida = viz.ctx.createGain();
    viz.volumen.connect(viz.analizador);
    viz.volumen.connect(viz.salida);
    viz.salida.connect(viz.ctx.destination);

    // Un solo <audio> reutilizado: createMediaElementSource sólo se puede llamar una vez.
    viz.elemento = new Audio();
    viz.ctx.createMediaElementSource(viz.elemento).connect(viz.volumen);
    conectarEventosElemento(viz.elemento);
    aplicarVolumen();
  }
  if (viz.ctx.state === "suspended") viz.ctx.resume();
}

// --- Estado visible ----------------------------------------------------------
// En pantallas táctiles no se puede arrastrar un archivo: no ofrecerlo.
const PUEDE_ARRASTRAR = matchMedia("(pointer: fine)").matches;
const INVITACION = PUEDE_ARRASTRAR ? " o arrastra un archivo aquí" : "";

function mostrarTitulo(texto, vacio = false) {
  ui.titulo.textContent = texto;
  ui.titulo.classList.toggle("vacio", vacio);
}

function actualizarEstado() {
  const sonando = (viz.elemento && !viz.elemento.paused) || !!viz.fuenteMic;
  ui.panel.dataset.estado = sonando ? "sonando" : "detenido";
  ui.pausa.setAttribute("aria-label", sonando ? "Pausa" : "Reproducir");
}

function nombreBonito(nombre) {
  return nombre.replace(/\.[^.]+$/, "").replace(/[_ ]\d{3}k(bps)?$/i, "").replace(/_+/g, " ");
}

// --- Fuentes -----------------------------------------------------------------
function detenerMic() {
  if (viz.fuenteMic) viz.fuenteMic.disconnect();
  if (viz.streamMic) viz.streamMic.getTracks().forEach((t) => t.stop());
  viz.fuenteMic = null;
  viz.streamMic = null;
  ui.mic.setAttribute("aria-pressed", "false");
  if (viz.salida) viz.salida.gain.value = 1;
}

function reproducirBlob(blob, titulo) {
  asegurarContexto();
  detenerMic();
  if (viz.url) URL.revokeObjectURL(viz.url);
  viz.url = URL.createObjectURL(blob);
  viz.elemento.src = viz.url;
  viz.elemento.play().catch((e) => console.warn(e));
  mostrarTitulo(titulo);
  viz.tituloNuevo = dibujarTitulo(titulo);
  ui.barra.disabled = false;
  marcarActual();
}

// Título que flota en el túnel: se dibuja aquí y Rust lo usa como textura.
// "Artista - Canción" va en dos tamaños. El tamaño debe coincidir con audio.rs.
const TITULO_ANCHO = 1280;
const TITULO_ALTO = 320;

function dibujarTitulo(texto) {
  const lienzo = document.createElement("canvas");
  lienzo.width = TITULO_ANCHO;
  lienzo.height = TITULO_ALTO;
  const c = lienzo.getContext("2d", { willReadFrequently: true });
  const fuente = (px, peso) => (c.font = `${peso} ${px}px "Segoe UI Variable Display", "Segoe UI", system-ui, sans-serif`);
  const maximo = TITULO_ANCHO - 60;
  const recortar = (s) => {
    if (c.measureText(s).width <= maximo) return s;
    while (s && c.measureText(s + "…").width > maximo) s = s.slice(0, -1);
    return s.trimEnd() + "…";
  };
  c.textAlign = "center";
  c.textBaseline = "middle";
  c.fillStyle = "#fff";
  c.shadowColor = "#000";
  c.shadowBlur = 16;
  c.strokeStyle = "rgb(0 0 0 / 0.75)";
  c.lineWidth = 12;
  c.lineJoin = "round";
  // Con borde oscuro, para que se lea sobre cubos claros.
  const escribir = (s, y) => {
    c.strokeText(s, TITULO_ANCHO / 2, y);
    c.fillText(s, TITULO_ANCHO / 2, y);
  };

  const corte = texto.indexOf(" - ");
  const artista = corte > 0 ? texto.slice(0, corte).trim() : "";
  const cancion = corte > 0 ? texto.slice(corte + 3).trim() : texto;

  // La canción en una línea si cabe; si no, más chica y en dos.
  fuente(92, 700);
  let lineas = [cancion];
  let alto = 104;
  if (c.measureText(cancion).width > maximo) {
    fuente(64, 700);
    alto = 76;
    let primera = "";
    const palabras = cancion.split(/\s+/);
    while (palabras.length && c.measureText((primera + " " + palabras[0]).trim()).width <= maximo) {
      primera = (primera + " " + palabras.shift()).trim();
    }
    lineas = primera ? [primera, palabras.join(" ")].filter(Boolean) : [cancion];
  }
  let y = (TITULO_ALTO - lineas.length * alto - (artista ? 60 : 0)) / 2;
  if (artista) {
    fuente(42, 400);
    escribir(recortar(artista), y + 30);
    y += 60;
    fuente(alto === 104 ? 92 : 64, 700);
  }
  for (const l of lineas) {
    escribir(recortar(l), y + alto / 2);
    y += alto;
  }
  return c.getImageData(0, 0, TITULO_ANCHO, TITULO_ALTO).data;
}

function reproducirArchivo(archivo) {
  if (!archivo) return;
  if (!archivo.type.startsWith("audio/") && !/\.(mp3|ogg|oga|opus|wav|m4a|aac|flac|webm)$/i.test(archivo.name)) {
    mostrarTitulo("Ese archivo no es de audio: prueba con mp3, ogg, wav, m4a o flac");
    return;
  }
  viz.carga++;
  viz.actual = -1;
  reproducirBlob(archivo, nombreBonito(archivo.name));
}

// Las pistas se descargan completas como blob: así se puede saltar con la
// barra aunque el servidor no soporte peticiones Range (python -m http.server).
async function reproducirPista(i) {
  if (!viz.lista.length) return;
  asegurarContexto(); // dentro del click, antes del await
  viz.actual = (i + viz.lista.length) % viz.lista.length;
  const nombre = viz.lista[viz.actual];
  const titulo = nombreBonito(nombre);
  const carga = ++viz.carga;
  marcarActual();
  mostrarTitulo("Cargando " + titulo + "…", true);
  try {
    const r = await fetch("music/" + encodeURIComponent(nombre));
    if (!r.ok) throw new Error(r.status + " " + r.statusText);
    const blob = await r.blob();
    if (carga !== viz.carga) return; // se eligió otra pista mientras cargaba
    reproducirBlob(blob, titulo);
  } catch (e) {
    if (carga === viz.carga) mostrarTitulo("No se pudo cargar " + titulo + ". Revisa que esté en music/");
    console.error(e);
  }
}

async function usarMicrofono() {
  asegurarContexto();
  if (viz.fuenteMic) {
    detenerMic();
    mostrarTitulo("Elige una canción" + INVITACION, true);
    actualizarEstado();
    return;
  }
  try {
    const stream = await navigator.mediaDevices.getUserMedia({
      audio: { echoCancellation: false, noiseSuppression: false, autoGainControl: false },
    });
    viz.elemento.pause();
    viz.streamMic = stream;
    viz.fuenteMic = viz.ctx.createMediaStreamSource(stream);
    viz.fuenteMic.connect(viz.volumen);
    viz.salida.gain.value = 0; // no mandar el micrófono a los parlantes (acople)
    ui.mic.setAttribute("aria-pressed", "true");
    ui.barra.disabled = true;
    mostrarTitulo("Micrófono");
    actualizarEstado();
  } catch (e) {
    mostrarTitulo("No se pudo abrir el micrófono: revisa el permiso del navegador");
    console.error(e);
  }
}

// --- Volumen (afecta también lo que se visualiza) ----------------------------
ui.volumen.value = localStorage.getItem("viz_volumen") ?? 100;

function aplicarVolumen() {
  const v = viz.silenciado ? 0 : ui.volumen.value / 100;
  if (viz.volumen) viz.volumen.gain.setTargetAtTime(v * v, viz.ctx.currentTime, 0.02); // curva perceptual
  ui.volumen.style.setProperty("--progreso", ui.volumen.value + "%");
  const mudo = viz.silenciado || ui.volumen.value == 0;
  ui.silencio.setAttribute("aria-pressed", String(mudo));
  ui.silencio.setAttribute("aria-label", mudo ? "Activar sonido" : "Silenciar");
}

function cambiarVolumen(delta) {
  viz.silenciado = false;
  ui.volumen.value = Math.max(0, Math.min(100, Number(ui.volumen.value) + delta));
  localStorage.setItem("viz_volumen", ui.volumen.value);
  aplicarVolumen();
}

function alternarSilencio() {
  if (ui.volumen.value == 0) {
    cambiarVolumen(50);
    return;
  }
  viz.silenciado = !viz.silenciado;
  aplicarVolumen();
}

ui.volumen.addEventListener("input", () => cambiarVolumen(0));
ui.silencio.addEventListener("click", alternarSilencio);
aplicarVolumen();

// --- Plugin para miniquad: expone las muestras a Rust ------------------------
miniquad_add_plugin({
  name: "viz_audio",
  version: 3,
  register_plugin(importObject) {
    importObject.env.viz_muestras = function (ptr, len) {
      if (!viz.analizador || len !== N_MUESTRAS) return 0;
      // La memoria de wasm puede crecer: crear la vista en cada llamada.
      viz.analizador.getFloatTimeDomainData(new Float32Array(wasm_memory.buffer, ptr, len));
      return len;
    };
    importObject.env.viz_titulo = function (ptr, len) {
      if (!viz.tituloNuevo || len !== viz.tituloNuevo.length) return 0;
      new Uint8Array(wasm_memory.buffer, ptr, len).set(viz.tituloNuevo);
      viz.tituloNuevo = null;
      return 1;
    };
    importObject.env.viz_color_mezcla = function (rgb) {
      viz.colorMezcla = rgb >>> 0;
    };
  },
});

// La interfaz toma el color que Rust está dibujando (graves=R, medios=G, agudos=B).
function seguirColor() {
  if (viz.colorMezcla !== viz.colorPintado) {
    viz.colorPintado = viz.colorMezcla;
    const c = viz.colorMezcla;
    const rgb = [(c >> 16) & 255, (c >> 8) & 255, c & 255];
    // En silencio el color es negro: mezclar con un gris azulado y aclarar para que se lea.
    const fuerza = Math.max(...rgb) / 255;
    const base = [150, 170, 200];
    const final = rgb.map((v, i) => {
      const m = base[i] + (v - base[i]) * fuerza;
      return Math.round(m + (255 - m) * 0.2);
    });
    document.documentElement.style.setProperty("--mezcla", `rgb(${final.join(" ")})`);
  }
  requestAnimationFrame(seguirColor);
}
requestAnimationFrame(seguirColor);

// --- Lista de canciones de la carpeta music/ ---------------------------------
async function cargarLista() {
  try {
    const r = await fetch("music/lista.json", { cache: "no-cache" });
    if (!r.ok) return;
    viz.lista = await r.json();
  } catch {
    return;
  }
  if (!viz.lista.length) return;
  ui.lista.replaceChildren(
    ...viz.lista.map((nombre, i) => {
      const li = document.createElement("li");
      const b = document.createElement("button");
      const texto = document.createElement("span");
      b.type = "button";
      texto.textContent = nombreBonito(nombre);
      b.title = nombreBonito(nombre);
      b.append(texto);
      b.addEventListener("click", () => {
        reproducirPista(i);
        alternarLista(false); // despejar la escena
      });
      li.append(b);
      return li;
    })
  );
  ui.listaCuenta.textContent = viz.lista.length === 1 ? "1 canción" : viz.lista.length + " canciones";
  ui.anterior.hidden = false;
  ui.siguiente.hidden = false;
  ui.verLista.hidden = false;
  alternarLista(true);
  mostrarTitulo("Elige una canción de la lista" + INVITACION, true);
}

function alternarLista(abrir = ui.listaPanel.hidden) {
  ui.listaPanel.hidden = !abrir;
  ui.verLista.setAttribute("aria-expanded", String(abrir));
}

function marcarActual() {
  [...ui.lista.children].forEach((li, i) => {
    li.classList.toggle("actual", i === viz.actual);
    const b = li.firstElementChild;
    if (i === viz.actual) b.setAttribute("aria-current", "true");
    else b.removeAttribute("aria-current");
  });
}

ui.verLista.addEventListener("click", () => alternarLista());
if (!PUEDE_ARRASTRAR) mostrarTitulo("Elige una canción", true);

// --- Reproducción y barra ----------------------------------------------------
function formato(s) {
  if (!isFinite(s)) return "0:00";
  const m = Math.floor(s / 60);
  return m + ":" + String(Math.floor(s % 60)).padStart(2, "0");
}

function pintarBarra(fraccion) {
  ui.barra.style.setProperty("--progreso", fraccion * 100 + "%");
}

function conectarEventosElemento(el) {
  const actualizarTiempo = () => {
    if (viz.arrastrandoBarra) return; // no pelear con el usuario
    const f = el.duration ? el.currentTime / el.duration : 0;
    ui.barra.value = f * 1000;
    pintarBarra(f);
    ui.tiempo.textContent = formato(el.currentTime) + " / " + formato(el.duration);
  };
  el.addEventListener("timeupdate", actualizarTiempo);
  el.addEventListener("loadedmetadata", actualizarTiempo);
  el.addEventListener("play", actualizarEstado);
  el.addEventListener("pause", actualizarEstado);
  el.addEventListener("ended", () => {
    if (viz.actual >= 0) reproducirPista(viz.actual + 1);
  });
  el.addEventListener("error", () => {
    if (el.src) mostrarTitulo("El navegador no pudo reproducir este archivo");
  });
}

function alternarPausa() {
  if (viz.fuenteMic) {
    usarMicrofono(); // apaga el micrófono
    return;
  }
  if (!viz.elemento || !viz.elemento.src) {
    if (viz.lista.length) reproducirPista(0);
    else ui.archivo.click();
    return;
  }
  asegurarContexto();
  if (viz.elemento.paused) viz.elemento.play();
  else viz.elemento.pause();
}

function saltar() {
  const el = viz.elemento;
  if (el && el.duration) el.currentTime = (ui.barra.value / 1000) * el.duration;
}

ui.barra.addEventListener("pointerdown", () => (viz.arrastrandoBarra = true));
ui.barra.addEventListener("input", () => {
  const el = viz.elemento;
  pintarBarra(ui.barra.value / 1000);
  if (el && el.duration) {
    ui.tiempo.textContent = formato((ui.barra.value / 1000) * el.duration) + " / " + formato(el.duration);
  }
  if (!viz.arrastrandoBarra) saltar(); // teclado
});
ui.barra.addEventListener("change", () => {
  viz.arrastrandoBarra = false;
  saltar();
});
window.addEventListener("pointerup", () => {
  if (viz.arrastrandoBarra) {
    viz.arrastrandoBarra = false;
    saltar();
  }
});

ui.archivo.addEventListener("change", (e) => {
  reproducirArchivo(e.target.files[0]);
  e.target.value = ""; // permitir volver a elegir el mismo archivo
});
ui.mic.addEventListener("click", usarMicrofono);
ui.pausa.addEventListener("click", alternarPausa);
ui.anterior.addEventListener("click", () => reproducirPista(viz.actual - 1));
ui.siguiente.addEventListener("click", () => reproducirPista(viz.actual + 1));

// --- Pantalla completa (toda la página, para conservar el panel) --------------
// En iPhone no existe: ahí se oculta el botón.
ui.pantalla.hidden = !document.fullscreenEnabled;
function alternarPantalla() {
  if (!document.fullscreenEnabled) return;
  const cambio = document.fullscreenElement
    ? document.exitFullscreen()
    : document.documentElement.requestFullscreen({ navigationUI: "hide" });
  cambio.catch((e) => console.warn(e));
}
document.addEventListener("fullscreenchange", () => {
  const completa = !!document.fullscreenElement;
  ui.pantalla.setAttribute("aria-label", completa ? "Salir de pantalla completa" : "Pantalla completa");
  ui.pantalla.title = (completa ? "Salir de pantalla completa" : "Pantalla completa") + " (F)";
});
ui.pantalla.addEventListener("click", alternarPantalla);

// --- Teclado -----------------------------------------------------------------
window.addEventListener("keydown", (e) => {
  if (e.ctrlKey || e.metaKey || e.altKey) return;
  // Con un deslizador enfocado por teclado, las flechas lo mueven a él.
  if (e.target.type === "range" && e.code.startsWith("Arrow")) return;
  switch (e.code) {
    case "Space":
      if (e.target.tagName === "BUTTON" || e.target.type === "file") return; // el control enfocado ya responde
      e.preventDefault();
      alternarPausa();
      break;
    case "ArrowRight":
      if (viz.lista.length) reproducirPista(viz.actual + 1);
      break;
    case "ArrowLeft":
      if (viz.lista.length) reproducirPista(viz.actual - 1);
      break;
    case "ArrowUp":
      e.preventDefault();
      cambiarVolumen(5);
      break;
    case "ArrowDown":
      e.preventDefault();
      cambiarVolumen(-5);
      break;
    case "KeyF":
      if (!e.repeat) alternarPantalla();
      break;
    case "KeyM":
      alternarSilencio();
      break;
    case "KeyL":
      if (viz.lista.length) alternarLista();
      break;
  }
});

// Un control usado con el mouse no se queda con el foco: si no, las flechas
// moverían el deslizador y el espacio volvería a apretar el último botón.
// (detail es 0 cuando el "click" viene del teclado: ahí el foco se respeta.)
window.addEventListener("click", (e) => {
  if (e.detail > 0 && ui.panel.contains(document.activeElement)) document.activeElement.blur();
});

// --- Arrastrar y soltar un archivo en cualquier parte -------------------------
let tituloAntesDeArrastrar = null;
window.addEventListener("dragover", (e) => {
  e.preventDefault();
  if (!document.body.classList.contains("arrastrando")) {
    document.body.classList.add("arrastrando");
    tituloAntesDeArrastrar = [ui.titulo.textContent, ui.titulo.classList.contains("vacio")];
    mostrarTitulo("Suelta el archivo para reproducirlo");
  }
});
function terminarArrastre() {
  document.body.classList.remove("arrastrando");
  if (tituloAntesDeArrastrar) mostrarTitulo(...tituloAntesDeArrastrar);
  tituloAntesDeArrastrar = null;
}
window.addEventListener("dragleave", (e) => {
  if (!e.relatedTarget) terminarArrastre();
});
window.addEventListener("drop", (e) => {
  e.preventDefault();
  terminarArrastre();
  const archivos = [...e.dataTransfer.files];
  reproducirArchivo(archivos.find((f) => f.type.startsWith("audio/")) || archivos[0]);
});

// --- Ocultar el panel tras unos segundos sin mover el mouse mientras suena -----
let temporizador;
function mostrarPanel() {
  ui.panel.classList.remove("oculto");
  document.body.style.cursor = "";
  clearTimeout(temporizador);
  temporizador = setTimeout(() => {
    const sonando = ui.panel.dataset.estado === "sonando";
    if (sonando && !ui.panel.matches(":hover") && !ui.panel.querySelector(":focus-visible")) {
      ui.panel.classList.add("oculto");
      document.body.style.cursor = "none";
    }
  }, 3000);
}
["mousemove", "pointerdown", "touchstart", "keydown"].forEach((ev) => window.addEventListener(ev, mostrarPanel));
mostrarPanel();
cargarLista();
