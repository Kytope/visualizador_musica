//! Visualizador de música en Rust + macroquad, compilable a WebAssembly
//! para publicarlo en GitHub Pages.
//!
//! Traducción del sketch `cubes.pde` de Processing (Minim):
//! cubos que vuelan hacia la cámara (uno por banda), muros que laten,
//! líneas de espectro en las esquinas y un color cuyo tono sale de
//! graves / medios / agudos y cuyo brillo sale del volumen.

mod audio;
mod escena;

use audio::Analizador;
use escena::Escena;
use macroquad::prelude::*;

fn configuracion() -> Conf {
    Conf {
        window_title: "Visualizador de música".to_owned(),
        window_width: 1280,
        window_height: 720,
        high_dpi: true,
        sample_count: 4,
        ..Default::default()
    }
}

#[macroquad::main(configuracion)]
async fn main() {
    rand::srand(macroquad::miniquad::date::now().to_bits());

    let mut analizador = Analizador::new();
    let mut escena = Escena::new();

    loop {
        // Limitar dt evita saltos enormes al volver de una pestaña en segundo plano.
        let dt = get_frame_time().min(1.0 / 20.0);
        // El sketch avanza todo "por frame" a 60 fps: escalar para que en
        // pantallas de 120/144 Hz se mueva a la misma velocidad.
        let frames = dt * 60.0;
        analizador.actualizar(dt, frames);
        escena.frame(&analizador, frames);
        next_frame().await;
    }
}
