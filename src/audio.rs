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
            tiempo: 0.0,
        }
    }

    /// fft.getBand(i)
    pub fn banda(&self, i: usize) -> f32 {
        self.bandas.get(i).copied().unwrap_or(0.0)
    }

    /// `frames` = cuántos frames de 60 fps representa este frame (dt * 60).
    pub fn actualizar(&mut self, dt: f32, frames: f32) {
        self.tiempo += dt;
        if leer_muestras(&mut self.muestras, self.tiempo) == 0 {
            self.muestras.fill(0.0);
        }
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
