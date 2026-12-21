//! Análisis del audio, replicando a Minim en `cubes.pde`.
//!
//! El navegador entrega las últimas `N_FFT` muestras (mono, -1..1) y aquí se
//! calcula la FFT igual que `ddf.minim.analysis.FFT`: ventana rectangular y
//! magnitud sin normalizar (`sqrt(re² + im²)`). Así los puntajes quedan en la
//! misma escala que el sketch y sus constantes (25, 0.67, /150, ...) sirven tal cual.
//!
//! En escritorio (`cargo run`) se sintetiza una señal de prueba.

use std::f32::consts::TAU;

/// bufferSize de Minim por defecto.
pub const N_FFT: usize = 1024;
/// fft.specSize() = N/2 + 1.
pub const SPEC: usize = N_FFT / 2 + 1;

pub const SPEC_LOW: f32 = 0.03;
pub const SPEC_MID: f32 = 0.125;
pub const SPEC_HI: f32 = 0.20;

// Zonas para el color y los golpes, en índices de banda (~43 Hz cada una). No
// son las del sketch: aquéllas metían voces en los graves y cortaban en 4,4 kHz.
use std::ops::Range;
const GRAVES: Range<usize> = 1..5; // ~40-200 Hz
const MEDIOS: Range<usize> = 5..58; // hasta ~2,5 kHz
const AGUDOS: Range<usize> = 58..325; // hasta ~14 kHz
const BANDAS_CAJA: Range<usize> = 42..140; // ~1,8-6 kHz: el chasquido de la caja
const BANDAS_PLATILLOS: Range<usize> = 174..325; // ~7,5-14 kHz

/// scoreDecreaseRate (por frame a 60 fps).
const SCORE_DECREASE_RATE: f32 = 25.0;

pub struct Analizador {
    muestras: Vec<f32>,
    fft: Fft,
    bandas: Vec<f32>,
    /// Las mismas bandas con ventana de Hann: sin ella, un bajo fuerte se
    /// derrama sobre los agudos y tapa los platillos.
    limpias: Vec<f32>,
    /// Graves, medios y agudos, con bajada suave.
    zonas: [f32; 3],
    score_low: f32,
    score_mid: f32,
    score_hi: f32,
    pub score_global: f32,
    bombo: Detector,
    caja: Detector,
    platillos: Detector,
    destello: Destello,
    animo: Animo,
    pub mezcla: Mezcla,
    tiempo: f32,
}

impl Analizador {
    pub fn new() -> Self {
        Self {
            muestras: vec![0.0; N_FFT],
            fft: Fft::new(N_FFT),
            bandas: vec![0.0; SPEC],
            limpias: vec![0.0; SPEC],
            zonas: [0.0; 3],
            score_low: 0.0,
            score_mid: 0.0,
            score_hi: 0.0,
            score_global: 0.0,
            bombo: Detector::new(BOMBO),
            caja: Detector::new(CAJA),
            platillos: Detector::new(PLATILLOS),
            destello: Destello::default(),
            animo: Animo::default(),
            mezcla: Mezcla::default(),
            tiempo: 0.0,
        }
    }

    /// fft.getBand(i)
    pub fn banda(&self, i: usize) -> f32 {
        self.bandas.get(i).copied().unwrap_or(0.0)
    }

    pub fn bombo(&self) -> &Detector {
        &self.bombo
    }

    pub fn caja(&self) -> &Detector {
        &self.caja
    }

    pub fn platillos(&self) -> &Detector {
        &self.platillos
    }

    /// Destello blanco del último bombo fuerte: salta a 1 y decae a 0.
    pub fn destello(&self) -> f32 {
        self.destello.valor
    }

    /// 0 = la parte más calma de la canción, 0.5 = normal, 1 = clímax.
    pub fn animo(&self) -> f32 {
        self.animo.valor
    }

    /// `frames` = cuántos frames de 60 fps representa este frame (dt * 60).
    pub fn actualizar(&mut self, dt: f32, frames: f32) {
        self.tiempo += dt;
        if leer_muestras(&mut self.muestras, self.tiempo) == 0 {
            self.muestras.fill(0.0);
        }
        self.analizar(dt, frames);
    }

    fn analizar(&mut self, dt: f32, frames: f32) {
        self.fft.magnitudes(&self.muestras, &mut self.bandas, &mut self.limpias);

        // Mismos rangos que los for del sketch: i < specSize * specX.
        let limite = |f: f32| (SPEC as f32 * f).ceil() as usize;
        let suma = |a: usize, b: usize| self.bandas[a..b].iter().sum::<f32>();
        let low = suma(0, limite(SPEC_LOW));
        let mid = suma((SPEC as f32 * SPEC_LOW) as usize, limite(SPEC_MID));
        let hi = suma((SPEC as f32 * SPEC_MID) as usize, limite(SPEC_HI));

        // "Faire ralentir la descente": si baja, cae 25 por frame.
        let caida = SCORE_DECREASE_RATE * frames;
        let suavizar = |viejo: f32, nuevo: f32| {
            if viejo > nuevo { (viejo - caida).max(nuevo) } else { nuevo }
        };
        self.score_low = suavizar(self.score_low, low);
        self.score_mid = suavizar(self.score_mid, mid);
        self.score_hi = suavizar(self.score_hi, hi);

        self.score_global = 0.66 * self.score_low + 0.8 * self.score_mid + self.score_hi;

        let limpia = |r: Range<usize>| self.limpias[r].iter().sum::<f32>();
        let ahora = [limpia(GRAVES), limpia(MEDIOS), limpia(AGUDOS)];
        let baja = (-dt / 0.15).exp();
        for (zona, nuevo) in self.zonas.iter_mut().zip(ahora) {
            *zona = nuevo.max(*zona * baja);
        }

        // El bombo usa las bandas sin ventana, que reaccionan un poco antes.
        let graves = suma(GRAVES.start, GRAVES.end);
        self.bombo.actualizar(graves, dt);
        self.destello.actualizar(&self.bombo, graves, dt);
        self.caja.actualizar(limpia(BANDAS_CAJA), dt);
        self.platillos.actualizar(limpia(BANDAS_PLATILLOS), dt);
        self.animo.actualizar(ahora.iter().sum(), dt);
        self.mezcla.actualizar(self.zonas, self.score_global, dt);
    }
}

// ---------------------------------------------------------------------------
// Detección de golpes
// ---------------------------------------------------------------------------

struct Ajustes {
    /// Cuánto debe superar la energía a su promedio del último segundo.
    umbral: f32,
    /// Cuánto debe crecer respecto del frame anterior (ataque, no cola).
    subida: f32,
    /// Separación mínima entre golpes, en segundos.
    espera: f32,
    /// Por debajo de esto es ruido o silencio.
    piso: f32,
    /// Energía con la que el pulso llega a 1.
    pleno: f32,
    /// Fracción de un ataque típico que hay que alcanzar: descarta los débiles,
    /// como el "clic" del bombo, que también suena en la zona de la caja.
    exigencia: f32,
    /// Qué tan rápido se apaga el pulso.
    decae: f32,
}

const BOMBO: Ajustes =
    Ajustes { umbral: 1.4, subida: 1.1, espera: 0.25, piso: 4.0, pleno: 250.0, exigencia: 0.0, decae: 7.0 };
const CAJA: Ajustes =
    Ajustes { umbral: 1.7, subida: 1.15, espera: 0.2, piso: 1.5, pleno: 200.0, exigencia: 1.25, decae: 6.0 };
const PLATILLOS: Ajustes =
    Ajustes { umbral: 1.3, subida: 1.12, espera: 0.1, piso: 0.5, pleno: 80.0, exigencia: 0.2, decae: 12.0 };

/// Detecta golpes comparando la energía de una zona con su promedio reciente.
/// Al ser una comparación relativa funciona igual en canciones suaves o
/// fuertes; la fuerza sí depende del nivel, o sea, del volumen que se oye.
pub struct Detector {
    ajustes: Ajustes,
    promedio: f32,
    anterior: f32,
    /// Energía típica de los últimos ataques, y cuántos van.
    tipico: f32,
    ataques: f32,
    /// Segundos desde el último golpe.
    desde: f32,
    pulso: f32,
}

impl Detector {
    fn new(ajustes: Ajustes) -> Self {
        Self { ajustes, promedio: 0.0, anterior: 0.0, tipico: 0.0, ataques: 0.0, desde: 1.0, pulso: 0.0 }
    }

    /// `true` sólo en el frame en que empieza un golpe.
    pub fn hay_golpe(&self) -> bool {
        self.desde == 0.0
    }

    /// Fuerza del último golpe: salta hasta 1 y decae a 0.
    pub fn pulso(&self) -> f32 {
        self.pulso
    }

    fn actualizar(&mut self, energia: f32, dt: f32) {
        let a = &self.ajustes;
        self.desde += dt;
        self.pulso *= (-dt * a.decae).exp();
        // Se olvida de a poco, para adaptarse si la canción baja.
        self.tipico *= (-dt / 8.0).exp();

        let ataque = energia > a.piso
            && energia > self.promedio * a.umbral
            && energia > self.anterior * a.subida
            && self.desde >= a.espera;
        if ataque {
            if energia >= self.tipico * a.exigencia {
                self.desde = 0.0;
                self.pulso = self.pulso.max((energia / a.pleno).sqrt().min(1.0));
            }
            // Los primeros pesan más, para aprender rápido al empezar.
            self.ataques += 1.0;
            self.tipico += (energia - self.tipico) * (1.0 / self.ataques).max(0.2);
        }

        // Promedio móvil de ~1 s, independiente de los Hz de la pantalla.
        self.promedio += (energia - self.promedio) * (1.0 - (-dt).exp());
        self.anterior = energia;
    }
}

/// Destello blanco, sólo en los bombos más fuertes que los anteriores.
#[derive(Default)]
struct Destello {
    tipico: f32,
    desde: f32,
    valor: f32,
}

impl Destello {
    /// Cuánto debe superar un golpe a los anteriores.
    const FUERTE: f32 = 1.15;
    /// Separación mínima en segundos: menos de 3 destellos por segundo, el
    /// límite recomendado para personas fotosensibles.
    const ESPERA: f32 = 0.5;

    fn actualizar(&mut self, bombo: &Detector, graves: f32, dt: f32) {
        self.desde += dt;
        self.valor *= (-dt * 9.0).exp();
        if bombo.hay_golpe() {
            if graves > self.tipico * Self::FUERTE && self.desde >= Self::ESPERA {
                self.desde = 0.0;
                self.valor = bombo.pulso();
            }
            self.tipico += (graves - self.tipico) * 0.2;
        }
    }
}

// ---------------------------------------------------------------------------
// Calma y clímax
// ---------------------------------------------------------------------------

/// Ubica la energía de los últimos segundos entre la mínima y la máxima que
/// viene teniendo la canción (en escala logarítmica).
struct Animo {
    oyendo: f32,
    callado: f32,
    corta: f32,
    min: f32,
    max: f32,
    valor: f32,
}

impl Default for Animo {
    fn default() -> Self {
        Self { oyendo: 0.0, callado: 0.0, corta: 0.0, min: 0.0, max: 0.0, valor: 0.5 }
    }
}

impl Animo {
    /// Segundos que promedia la energía "de ahora".
    const VENTANA: f32 = 1.5;
    /// Memoria del mínimo y el máximo.
    const MEMORIA: f32 = 60.0;
    /// Diferencia (logaritmo natural) entre calma y clímax en una canción con
    /// contraste. Si la canción es pareja, el ánimo se queda cerca de 0.5.
    const CONTRASTE: f32 = 0.9;

    fn actualizar(&mut self, energia: f32, dt: f32) {
        let mut meta = 0.5;
        if energia < 1.0 {
            self.callado += dt;
            // Pausa o cambio de canción: empezar de nuevo.
            if self.callado > 0.3 {
                self.oyendo = 0.0;
            }
        } else {
            self.callado = 0.0;
            self.oyendo += dt;
            let k = 1.0 - (-dt / self.oyendo.min(Self::VENTANA)).exp();
            self.corta += (energia - self.corta) * k;
            let nivel = self.corta.ln();
            if self.oyendo < Self::VENTANA {
                (self.min, self.max) = (nivel, nivel);
            }
            let olvido = 1.0 - (-dt / Self::MEMORIA).exp();
            self.min = (self.min + (nivel - self.min) * olvido).min(nivel);
            self.max = (self.max + (nivel - self.max) * olvido).max(nivel);
            let rango = self.max - self.min;
            if rango > 0.01 {
                let posicion = (nivel - self.min) / rango;
                meta = 0.5 + (posicion - 0.5) * (rango / Self::CONTRASTE).min(1.0);
            }
        }
        self.valor += (meta - self.valor) * (1.0 - (-dt / 0.6).exp());
    }
}

// ---------------------------------------------------------------------------
// Color de la mezcla
// ---------------------------------------------------------------------------

/// Tono y brillo por separado. El tono (rojo = graves, verde = medios, azul =
/// agudos) sale de comparar cada zona con su propio promedio reciente: los
/// agudos tienen mucha menos energía que los graves y en valores absolutos
/// nunca ganarían. El brillo sale del nivel, o sea, del volumen que se oye.
pub struct Mezcla {
    promedios: [f32; 3],
    /// Segundos con sonido, para que el promedio se asiente rápido al empezar.
    oyendo: f32,
    /// Canales 0..1; el mayor vale ~1.
    pub tono: [f32; 3],
    /// 0..1, se acerca a 1 sin llegar a cortarse.
    pub brillo: f32,
}

impl Default for Mezcla {
    fn default() -> Self {
        Self { promedios: [0.0; 3], oyendo: 0.0, tono: [1.0; 3], brillo: 0.0 }
    }
}

impl Mezcla {
    /// Memoria del promedio de cada zona, en segundos.
    const MEMORIA: f32 = 4.0;
    /// Cuánto se exageran las diferencias entre zonas.
    const CONTRASTE: f32 = 1.5;
    /// Parte del gris común a los tres canales que se quita (1 = colores puros).
    const PUREZA: f32 = 0.9;
    /// Nivel de referencia del brillo: más alto = imagen más oscura.
    const NIVEL: f32 = 400.0;

    fn actualizar(&mut self, zonas: [f32; 3], global: f32, dt: f32) {
        self.brillo = (global / (global + Self::NIVEL)).powf(0.6);
        if global < 1.0 {
            self.oyendo = 0.0; // silencio: conservar el último tono
            return;
        }
        self.oyendo += dt;
        let k = 1.0 - (-dt / self.oyendo.min(Self::MEMORIA)).exp();
        let mut tono = [0.0; 3];
        for i in 0..3 {
            self.promedios[i] += (zonas[i] - self.promedios[i]) * k;
            tono[i] = (zonas[i] / self.promedios[i].max(0.5)).powf(Self::CONTRASTE);
        }
        let mayor = tono.iter().copied().fold(1e-6, f32::max);
        let gris = tono.iter().copied().fold(f32::MAX, f32::min) / mayor * Self::PUREZA;
        // Suavizado de ~60 ms para que el tono cambie sin parpadear.
        let s = 1.0 - (-dt / 0.06).exp();
        for i in 0..3 {
            self.tono[i] += ((tono[i] / mayor - gris) / (1.0 - gris) - self.tono[i]) * s;
        }
    }
}

// ---------------------------------------------------------------------------
// FFT radix-2 (Cooley-Tukey iterativa), sin ventana ni normalización, como Minim
// ---------------------------------------------------------------------------

struct Fft {
    n: usize,
    invertido: Vec<usize>,
    cos: Vec<f32>,
    sin: Vec<f32>,
    re: Vec<f32>,
    im: Vec<f32>,
}

impl Fft {
    fn new(n: usize) -> Self {
        assert!(n.is_power_of_two());
        let bits = n.trailing_zeros();
        Self {
            n,
            invertido: (0..n).map(|i| i.reverse_bits() >> (usize::BITS - bits)).collect(),
            cos: (0..n / 2).map(|k| (TAU * k as f32 / n as f32).cos()).collect(),
            sin: (0..n / 2).map(|k| (TAU * k as f32 / n as f32).sin()).collect(),
            re: vec![0.0; n],
            im: vec![0.0; n],
        }
    }

    /// `salida` = ventana rectangular (Minim); `hann` = ventana de Hann.
    fn magnitudes(&mut self, entrada: &[f32], salida: &mut [f32], hann: &mut [f32]) {
        let n = self.n;
        for i in 0..n {
            self.re[self.invertido[i]] = entrada[i];
            self.im[i] = 0.0;
        }
        let mut tam = 2;
        while tam <= n {
            let mitad = tam / 2;
            let paso = n / tam;
            for inicio in (0..n).step_by(tam) {
                for k in 0..mitad {
                    // Twiddle e^{-2πik/tam}
                    let (c, s) = (self.cos[k * paso], self.sin[k * paso]);
                    let a = inicio + k;
                    let b = a + mitad;
                    let tr = self.re[b] * c + self.im[b] * s;
                    let ti = self.im[b] * c - self.re[b] * s;
                    self.re[b] = self.re[a] - tr;
                    self.im[b] = self.im[a] - ti;
                    self.re[a] += tr;
                    self.im[a] += ti;
                }
            }
            tam *= 2;
        }
        for (i, m) in salida.iter_mut().enumerate().take(n / 2 + 1) {
            *m = (self.re[i] * self.re[i] + self.im[i] * self.im[i]).sqrt();
        }
        // Aplicar Hann equivale a restarle a cada banda la mitad de sus vecinas.
        for (i, m) in hann.iter_mut().enumerate().take(n / 2 + 1) {
            let (a, b) = ((i + n - 1) % n, (i + 1) % n);
            let re = 0.5 * self.re[i] - 0.25 * (self.re[a] + self.re[b]);
            let im = 0.5 * self.im[i] - 0.25 * (self.im[a] + self.im[b]);
            *m = (re * re + im * im).sqrt();
        }
    }
}

// ---------------------------------------------------------------------------
// Fuente de muestras
// ---------------------------------------------------------------------------

#[cfg(target_arch = "wasm32")]
#[link(wasm_import_module = "env")]
unsafe extern "C" {
    /// Implementada en `web/audio.js`: escribe las últimas `len` muestras
    /// (AnalyserNode.getFloatTimeDomainData) y devuelve cuántas escribió.
    fn viz_muestras(ptr: *mut f32, len: u32) -> u32;
}

#[cfg(target_arch = "wasm32")]
#[link(wasm_import_module = "env")]
unsafe extern "C" {
    /// Implementada en `web/audio.js`: copia el título nuevo dibujado como RGBA
    /// y devuelve 1; si no hay título nuevo, no toca nada y devuelve 0.
    fn viz_titulo(ptr: *mut u8, len: u32) -> u32;
}

/// Tamaño de la imagen del título; debe coincidir con `audio.js`.
pub const TITULO_ANCHO: u16 = 1280;
pub const TITULO_ALTO: u16 = 320;

/// Imagen RGBA del título si acaba de empezar otra canción. La dibuja el
/// navegador porque tiene fuentes para cualquier idioma.
#[cfg(target_arch = "wasm32")]
pub fn titulo_nuevo(buf: &mut Vec<u8>) -> bool {
    buf.resize(TITULO_ANCHO as usize * TITULO_ALTO as usize * 4, 0);
    unsafe { viz_titulo(buf.as_mut_ptr(), buf.len() as u32) == 1 }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn titulo_nuevo(_buf: &mut Vec<u8>) -> bool {
    false
}

/// gl.js compara esta versión con la del plugin `viz_audio` de `audio.js`.
#[cfg(target_arch = "wasm32")]
#[unsafe(no_mangle)]
pub extern "C" fn viz_audio_crate_version() -> u32 {
    3
}

#[cfg(target_arch = "wasm32")]
fn leer_muestras(buf: &mut [f32], _tiempo: f32) -> usize {
    unsafe { viz_muestras(buf.as_mut_ptr(), buf.len() as u32) as usize }
}

/// Señal de prueba para escritorio: bombo a 124 bpm, bajo, un acorde y hi-hat.
#[cfg(not(target_arch = "wasm32"))]
fn leer_muestras(buf: &mut [f32], t: f32) -> usize {
    use macroquad::rand::gen_range;
    let sr = 44_100.0;
    let n = buf.len();
    for (k, v) in buf.iter_mut().enumerate() {
        let ts = t - (n - k) as f32 / sr;
        let pulso = ts * 124.0 / 60.0;
        let fase = pulso.fract();
        let bombo = (-fase * 8.0).exp() * (TAU * (50.0 + 60.0 * (-fase * 30.0).exp()) * ts).sin();
        let bajo = ((110.0 * ts).fract() * 2.0 - 1.0) * if (pulso * 0.5).fract() < 0.75 { 0.25 } else { 0.0 };
        let acorde = [440.0, 554.4, 659.3]
            .iter()
            .map(|f| (TAU * f * ts).sin())
            .sum::<f32>()
            * 0.08
            * ((t * 0.4).sin() * 0.5 + 0.5);
        let hat = gen_range(-1.0, 1.0) * (-((pulso * 2.0 + 0.5).fract()) * 25.0).exp() * 0.3;
        *v = 0.7 * bombo + bajo + acorde + hat;
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Analiza `segundos` de `señal(t)` a `hz` frames por segundo y devuelve
    /// los instantes de [bombo, caja, platillos].
    fn golpes(senal: impl Fn(f32) -> f32, segundos: f32, hz: f32) -> [Vec<f32>; 3] {
        let mut an = Analizador::new();
        let dt = 1.0 / hz;
        let mut golpes = [vec![], vec![], vec![]];
        for f in 0..(segundos * hz) as usize {
            let t = f as f32 * dt;
            for (k, m) in an.muestras.iter_mut().enumerate() {
                let ts = t - (N_FFT - k) as f32 / 44_100.0;
                *m = if ts < 0.0 { 0.0 } else { senal(ts) };
            }
            an.analizar(dt, dt * 60.0);
            for (lista, d) in golpes.iter_mut().zip([&an.bombo, &an.caja, &an.platillos]) {
                if d.hay_golpe() {
                    lista.push(t);
                }
            }
        }
        golpes
    }

    fn contar_golpes(senal: impl Fn(f32) -> f32, segundos: f32, hz: f32) -> usize {
        golpes(senal, segundos, hz)[0].len()
    }

    /// Ruido repetible, -1..1.
    fn ruido(t: f32) -> f32 {
        let n = (t * 44_100.0).round() as u32;
        let n = (n ^ (n >> 7)).wrapping_mul(0x9E37_79B1);
        ((n ^ (n >> 15)).wrapping_mul(0x85EB_CA77) >> 8) as f32 / 8_388_608.0 - 1.0
    }

    /// Batería a 120: bombo en cada pulso, caja en 2 y 4, platillo a contratiempo,
    /// y un bajo sostenido por debajo.
    fn bateria(t: f32) -> f32 {
        let caja = (t - 0.5).rem_euclid(1.0);
        let plato = (t - 0.25).rem_euclid(0.5);
        // Restar la muestra anterior deja sólo los agudos del ruido.
        let brillo = ruido(t) - ruido(t - 1.0 / 44_100.0);
        0.6 * bombo(t)
            + 0.4 * (-caja * 22.0).exp() * ruido(t)
            + 0.08 * (-plato * 50.0).exp() * brillo
            + 0.15 * (TAU * 82.0 * t).sin()
    }

    #[test]
    fn separa_bombo_caja_y_platillos() {
        for hz in [60.0, 144.0] {
            // El primer segundo es para que aprenda cómo suena una caja típica.
            let [bombo, caja, platos] = golpes(bateria, 11.0, hz).map(|mut v| {
                v.retain(|t| *t > 1.0);
                v
            });
            assert!((17..=21).contains(&bombo.len()), "bombo a {hz} Hz: {bombo:?}");
            assert!((9..=11).contains(&caja.len()), "caja a {hz} Hz: {caja:?}");
            let en_caja = |t: &&f32| ((**t - 0.5).rem_euclid(1.0)) < 0.06;
            assert!(caja.iter().filter(en_caja).count() >= 9, "caja a {hz} Hz: {caja:?}");
            let a_contratiempo = platos.iter().filter(|t| (**t - 0.25).rem_euclid(0.5) < 0.06).count();
            assert!(a_contratiempo >= 17, "platillos a {hz} Hz: {platos:?}");
        }
    }

    #[test]
    fn el_animo_distingue_calma_y_climax() {
        let mut a = Animo::default();
        let mut correr = |energia: f32, segundos: usize| {
            for _ in 0..segundos * 60 {
                a.actualizar(energia, 1.0 / 60.0);
            }
            a.valor
        };
        assert!((correr(300.0, 10) - 0.5).abs() < 0.05, "canción pareja");
        assert!(correr(100.0, 8) < 0.15, "calma");
        assert!(correr(400.0, 8) > 0.85, "clímax");
    }

    /// Bombo a 120 por minuto.
    fn bombo(t: f32) -> f32 {
        let fase = (t * 2.0).fract() / 2.0;
        (-fase * 16.0).exp() * (TAU * 60.0 * fase).sin()
    }

    #[test]
    fn fft_ubica_un_seno_en_su_banda() {
        let mut fft = Fft::new(N_FFT);
        let seno: Vec<f32> = (0..N_FFT).map(|i| (TAU * 40.0 * i as f32 / N_FFT as f32).sin()).collect();
        let mut bandas = vec![0.0; SPEC];
        let mut hann = vec![0.0; SPEC];
        fft.magnitudes(&seno, &mut bandas, &mut hann);
        assert!((bandas[40] - N_FFT as f32 / 2.0).abs() < 1.0);
        assert!(bandas[39] < 1.0 && bandas[41] < 1.0);
        assert!((hann[40] - N_FFT as f32 / 4.0).abs() < 1.0 && hann[43] < 1.0);
    }

    #[test]
    fn detecta_cada_bombo_a_cualquier_hz_y_volumen() {
        for hz in [30.0, 60.0, 144.0] {
            for volumen in [0.1, 1.0] {
                let n = contar_golpes(|t| volumen * bombo(t), 10.0, hz);
                assert!((19..=21).contains(&n), "{n} golpes a {hz} Hz, volumen {volumen}");
            }
        }
    }

    /// Tres segundos parejos y después la zona `i` sube al doble.
    fn mezcla_subiendo(i: usize, volumen: f32) -> Mezcla {
        let mut m = Mezcla::default();
        // Proporciones típicas: muchos graves, pocos agudos.
        let mut zonas = [600.0 * volumen, 300.0 * volumen, 60.0 * volumen];
        for f in 0..200 {
            if f == 180 {
                zonas[i] *= 2.0;
            }
            m.actualizar(zonas, 0.66 * zonas[0] + 0.8 * zonas[1] + zonas[2], 1.0 / 60.0);
        }
        m
    }

    #[test]
    fn el_tono_sigue_a_la_zona_que_sube() {
        for i in 0..3 {
            let t = mezcla_subiendo(i, 1.0).tono;
            assert!((0..3).all(|j| j == i || t[j] < t[i] * 0.6), "zona {i}: {t:?}");
        }
    }

    #[test]
    fn el_volumen_cambia_el_brillo_y_no_el_tono() {
        let (fuerte, suave) = (mezcla_subiendo(2, 1.0), mezcla_subiendo(2, 0.1));
        for i in 0..3 {
            assert!((fuerte.tono[i] - suave.tono[i]).abs() < 0.01);
        }
        assert!(suave.brillo < fuerte.brillo * 0.5 && fuerte.brillo < 1.0);
    }

    #[test]
    fn no_inventa_golpes() {
        assert_eq!(contar_golpes(|_| 0.0, 5.0, 60.0), 0);
        // Un bajo sostenido sólo puede contar como golpe al empezar.
        let n = contar_golpes(|t| 0.5 * (TAU * 110.0 * t).sin(), 5.0, 60.0);
        assert!(n <= 1, "{n} golpes en un tono constante");
    }
}
