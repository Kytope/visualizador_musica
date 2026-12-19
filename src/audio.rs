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
/// scoreDecreaseRate (por frame a 60 fps).
const SCORE_DECREASE_RATE: f32 = 25.0;

pub struct Analizador {
    muestras: Vec<f32>,
    fft: Fft,
    bandas: Vec<f32>,
    pub score_low: f32,
    pub score_mid: f32,
    pub score_hi: f32,
    pub score_global: f32,
    golpes: DetectorGolpes,
    pub mezcla: Mezcla,
    tiempo: f32,
}

impl Analizador {
    pub fn new() -> Self {
        Self {
            muestras: vec![0.0; N_FFT],
            fft: Fft::new(N_FFT),
            bandas: vec![0.0; SPEC],
            score_low: 0.0,
            score_mid: 0.0,
            score_hi: 0.0,
            score_global: 0.0,
            golpes: DetectorGolpes::default(),
            mezcla: Mezcla::default(),
            tiempo: 0.0,
        }
    }

    /// fft.getBand(i)
    pub fn banda(&self, i: usize) -> f32 {
        self.bandas.get(i).copied().unwrap_or(0.0)
    }

    /// Empujón del último golpe de bombo: salta hasta 1 y decae a 0.
    pub fn pulso(&self) -> f32 {
        self.golpes.pulso
    }

    /// `true` sólo en el frame en que empieza un golpe.
    pub fn hay_golpe(&self) -> bool {
        self.golpes.desde == 0.0
    }

    /// Destello blanco del último golpe fuerte: salta a 1 y decae a 0.
    pub fn destello(&self) -> f32 {
        self.golpes.destello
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
        self.fft.magnitudes(&self.muestras, &mut self.bandas);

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

        // Bandas 1..=4: ~45-190 Hz, donde está el cuerpo del bombo.
        self.golpes.actualizar(suma(1, 5), dt);
        self.mezcla.actualizar([self.score_low, self.score_mid, self.score_hi], self.score_global, dt);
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
// Detección de golpes
// ---------------------------------------------------------------------------

/// Detecta golpes comparando los graves de ahora con su promedio reciente. Al
/// ser una comparación relativa funciona igual en canciones suaves o fuertes;
/// la fuerza del empujón sí depende del nivel, o sea, del volumen que se oye.
#[derive(Default)]
struct DetectorGolpes {
    promedio: f32,
    anterior: f32,
    /// Segundos desde el último golpe.
    desde: f32,
    pulso: f32,
    /// Graves típicos de los últimos golpes, para reconocer los fuertes.
    golpe_tipico: f32,
    desde_destello: f32,
    destello: f32,
}

impl DetectorGolpes {
    /// Cuánto deben superar los graves a su promedio.
    const UMBRAL: f32 = 1.4;
    /// Cuánto deben crecer respecto del frame anterior (ataque, no cola).
    const SUBIDA: f32 = 1.1;
    /// Separación mínima entre golpes, en segundos (máx. 240 por minuto).
    const ESPERA: f32 = 0.25;
    /// Por debajo de esto es ruido o silencio.
    const PISO: f32 = 4.0;
    /// Graves con los que el empujón llega a su máximo.
    const NIVEL_PLENO: f32 = 250.0;
    /// Cuánto debe superar un golpe a los anteriores para destellar en blanco.
    const FUERTE: f32 = 1.15;
    /// Separación mínima entre destellos, en segundos: menos de 3 por segundo,
    /// el límite recomendado para personas fotosensibles.
    const ESPERA_DESTELLO: f32 = 0.5;

    /// Devuelve `true` en el frame en que empieza un golpe.
    fn actualizar(&mut self, graves: f32, dt: f32) -> bool {
        self.desde += dt;
        self.desde_destello += dt;
        self.pulso *= (-dt * 7.0).exp();
        self.destello *= (-dt * 9.0).exp();

        let golpe = graves > Self::PISO
            && graves > self.promedio * Self::UMBRAL
            && graves > self.anterior * Self::SUBIDA
            && self.desde >= Self::ESPERA;
        if golpe {
            self.desde = 0.0;
            self.pulso = self.pulso.max((graves / Self::NIVEL_PLENO).sqrt().min(1.0));
            if graves > self.golpe_tipico * Self::FUERTE && self.desde_destello >= Self::ESPERA_DESTELLO {
                self.desde_destello = 0.0;
                self.destello = self.pulso;
            }
            self.golpe_tipico += (graves - self.golpe_tipico) * 0.2;
        }

        // Promedio móvil de ~1 s, independiente de los Hz de la pantalla.
        self.promedio += (graves - self.promedio) * (1.0 - (-dt).exp());
        self.anterior = graves;
        golpe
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

    fn magnitudes(&mut self, entrada: &[f32], salida: &mut [f32]) {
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

/// gl.js compara esta versión con la del plugin `viz_audio` de `audio.js`.
#[cfg(target_arch = "wasm32")]
#[unsafe(no_mangle)]
pub extern "C" fn viz_audio_crate_version() -> u32 {
    2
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

    /// Analiza `segundos` de `señal(t)` a `hz` frames por segundo y cuenta los golpes.
    fn contar_golpes(senal: impl Fn(f32) -> f32, segundos: f32, hz: f32) -> usize {
        let mut an = Analizador::new();
        let dt = 1.0 / hz;
        let mut golpes = 0;
        for f in 0..(segundos * hz) as usize {
            let t = f as f32 * dt;
            for (k, m) in an.muestras.iter_mut().enumerate() {
                let ts = t - (N_FFT - k) as f32 / 44_100.0;
                *m = if ts < 0.0 { 0.0 } else { senal(ts) };
            }
            an.analizar(dt, dt * 60.0);
            golpes += an.hay_golpe() as usize;
        }
        golpes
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
        fft.magnitudes(&seno, &mut bandas);
        assert!((bandas[40] - N_FFT as f32 / 2.0).abs() < 1.0);
        assert!(bandas[39] < 1.0 && bandas[41] < 1.0);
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
