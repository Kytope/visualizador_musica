//! Traducción directa de `cubes.pde`.
//!
//! Se trabaja en las coordenadas de Processing (x: 0..width, y: 0..height
//! hacia abajo, z hacia el espectador) sobre una pantalla virtual de 1080 px
//! de alto, con la cámara por defecto de P3D (fov 60°, ojo en
//! z = (height/2)/tan(30°)). Así todas las constantes del sketch valen tal cual.
//! Todo lo que el sketch hace "por frame" se escala por `frames` (dt * 60).
//!
//! Agregados que no están en el sketch: el empujón de cámara y la onda de choque
//! (bombo), el giro (caja), las chispas (platillos), la calma y el clímax, el
//! título flotante y el color por profundidad (cada objeto usa el color que sonaba hace
//! `retardo(z)` segundos, así los cambios recorren el túnel hacia el fondo).

use std::collections::VecDeque;

use crate::audio::{Analizador, SPEC, SPEC_HI, TITULO_ALTO, TITULO_ANCHO, titulo_nuevo};

// Avisa a la interfaz web el color global de la mezcla (0xRRGGBB) para que
// los controles lo usen. Implementada en `web/audio.js`.
#[cfg(target_arch = "wasm32")]
#[link(wasm_import_module = "env")]
unsafe extern "C" {
    fn viz_color_mezcla(rgb: u32);
}

fn publicar_color(c: Color) {
    let _rgb = ((c.r * 255.0) as u32) << 16 | ((c.g * 255.0) as u32) << 8 | (c.b * 255.0) as u32;
    #[cfg(target_arch = "wasm32")]
    unsafe {
        viz_color_mezcla(_rgb)
    }
}
use macroquad::prelude::*;

/// Alto de la pantalla virtual (el sketch corre en fullScreen 1080p).
const ALTO: f32 = 1080.0;
const N_MUROS: usize = 500;
/// Cuánto avanza la cámara con un golpe de bombo a pleno (el ojo está a ~935).
const EMPUJON: f32 = 110.0;
/// Segundos que tarda un cambio de color en recorrer el túnel (10000 unidades).
const RETARDO_FONDO: f32 = 1.5;
/// Velocidad de la onda de choque (unidades por segundo) y ancho de su halo.
const VEL_ONDA: f32 = 7000.0;
const HALO_ONDA: f32 = 450.0;
/// Giro de la cámara con cada caja, en radianes.
const GIRO: f32 = 0.06;
/// Chispas por golpe de platillo, cuánto viven (segundos) y tope total.
const CHISPAS: usize = 12;
const VIDA_CHISPA: f32 = 0.55;
const MAX_CHISPAS: usize = 240;
/// Cuánto se curva el fondo del túnel en pleno clímax.
const CURVA: f32 = 2200.0;
/// Cuánto se mece la cámara en la calma.
const VAIVEN: f32 = 70.0;
/// Segundos que dura el título en pantalla.
const DURA_TITULO: f32 = 6.0;

/// color(r, g, b) de Processing: canales 0..255 que saturan.
fn rgb(r: f32, g: f32, b: f32, a: f32) -> Color {
    Color::new(
        (r / 255.0).clamp(0.0, 1.0),
        (g / 255.0).clamp(0.0, 1.0),
        (b / 255.0).clamp(0.0, 1.0),
        (a / 255.0).clamp(0.0, 1.0),
    )
}

struct Cubo {
    x: f32,
    y: f32,
    z: f32,
    rot: Vec3,
    suma_rot: Vec3,
    /// Pequeña desviación por canal respecto del color global (≈ 1).
    matiz: Vec3,
    /// Brillo propio: unos cubos algo más oscuros, otros algo más claros.
    brillo: f32,
}

impl Cubo {
    const STARTING_Z: f32 = -10000.0;
    const MAX_Z: f32 = 1000.0;

    fn new(ancho: f32) -> Self {
        Self {
            x: rand::gen_range(0.0, ancho),
            y: rand::gen_range(0.0, ALTO),
            z: rand::gen_range(Self::STARTING_Z, Self::MAX_Z),
            rot: vec3(rand::gen_range(0.0, 1.0), rand::gen_range(0.0, 1.0), rand::gen_range(0.0, 1.0)),
            suma_rot: Vec3::ZERO,
            matiz: Self::matiz_al_azar(),
            brillo: rand::gen_range(0.7, 1.1),
        }
    }

    fn matiz_al_azar() -> Vec3 {
        let r = || rand::gen_range(0.82, 1.18);
        vec3(r(), r(), r())
    }

    /// El color que corresponde a su profundidad, con una variación leve propia
    /// de cada cubo.
    fn color(&self, global: Color) -> Color {
        let c = vec3(global.r, global.g, global.b) * self.matiz * self.brillo;
        Color::new(c.x.min(1.0), c.y.min(1.0), c.z.min(1.0), 1.0)
    }
}

#[derive(Clone, Copy)]
struct Mur {
    x: f32,
    y: f32,
    z: f32,
    size_x: f32,
    size_y: f32,
}

impl Mur {
    const STARTING_Z: f32 = -10000.0;
    const MAX_Z: f32 = 50.0;
}

/// Mezcla de `a` hacia blanco; t = 0..1.
fn aclarar(c: Color, t: f32) -> Color {
    let f = |v: f32| v + (1.0 - v) * t;
    Color::new(f(c.r), f(c.g), f(c.b), c.a)
}

fn oscurecer(c: Color, k: f32, alfa: f32) -> Color {
    Color::new(c.r * k, c.g * k, c.b * k, (alfa / 255.0).clamp(0.0, 1.0))
}

/// Hace cuántos segundos sonaba el color que se ve a esta profundidad.
fn retardo(z: f32) -> f32 {
    (-z).max(0.0) / 10000.0 * RETARDO_FONDO
}

/// Colores de los últimos segundos, del más nuevo al más viejo.
#[derive(Default)]
struct Historial {
    reloj: f32,
    colores: VecDeque<(f32, Color)>,
}

impl Historial {
    fn agregar(&mut self, c: Color, dt: f32) {
        self.reloj += dt;
        self.colores.push_front((self.reloj, c));
        while self.colores.back().is_some_and(|(t, _)| self.reloj - t > RETARDO_FONDO + 0.2) {
            self.colores.pop_back();
        }
    }

    fn en(&self, z: f32) -> Color {
        let t = self.reloj - retardo(z);
        let i = self.colores.partition_point(|(ti, _)| *ti > t);
        // Recién empezado no hay historia: usar lo más viejo que haya.
        self.colores.get(i).or(self.colores.back()).map_or(BLACK, |(_, c)| *c)
    }
}

/// Anillo de luz que nace en la cámara con cada golpe y corre hacia el fondo.
struct Onda {
    z: f32,
    fuerza: f32,
}

/// Destello con forma de estrella que nace con un platillo.
struct Chispa {
    x: f32,
    y: f32,
    z: f32,
    tam: f32,
    edad: f32,
}

/// Nombre de la canción que flota en el túnel cuando empieza.
struct Titulo {
    textura: Texture2D,
    edad: f32,
}

impl Titulo {
    /// Profundidad y opacidad: llega desde el fondo, flota y sale por la cámara.
    fn trayecto(&self) -> (f32, f32) {
        let t = self.edad;
        let salida = ((t - (DURA_TITULO - 1.0)) / 1.0).max(0.0);
        let llegada = (1.0 - t / 1.4).max(0.0);
        let z = -350.0 + 30.0 * t - 6000.0 * llegada.powi(3) + 900.0 * salida.powi(2);
        (z, (t / 0.8).min(1.0) * (1.0 - salida))
    }
}

pub struct Escena {
    chispas: Vec<Chispa>,
    /// Sentido del próximo giro: alterna con cada caja.
    lado: f32,
    /// Reloj de los movimientos lentos.
    reloj: f32,
    titulo: Option<Titulo>,
    pixeles: Vec<u8>,
    historial: Historial,
    ondas: Vec<Onda>,
    cubos: Vec<Cubo>,
    murs: Vec<Mur>,
    ancho: f32,
}

impl Escena {
    pub fn new() -> Self {
        let ancho = ancho_virtual();
        // Un cubo por banda: nbCubes = specSize * specHi
        let nb_cubos = (SPEC as f32 * SPEC_HI) as usize;
        let murs = (0..N_MUROS)
            .map(|i| {
                let (x, y, sx, sy) = match i % 4 {
                    0 => (0.0, ALTO / 2.0, 10.0, ALTO),     // gauche
                    1 => (ancho, ALTO / 2.0, 10.0, ALTO),   // droite
                    2 => (ancho / 2.0, ALTO, ancho, 10.0),  // bas
                    _ => (ancho / 2.0, 0.0, ancho, 10.0),   // haut
                };
                Mur { x, y, z: rand::gen_range(Mur::STARTING_Z, Mur::MAX_Z), size_x: sx, size_y: sy }
            })
            .collect();
        Self {
            historial: Historial::default(),
            ondas: Vec::new(),
            chispas: Vec::new(),
            lado: 1.0,
            reloj: 0.0,
            titulo: None,
            pixeles: Vec::new(),
            cubos: (0..nb_cubos).map(|_| Cubo::new(ancho)).collect(),
            murs,
            ancho,
        }
    }

    /// Avanza y dibuja un frame (el `draw()` del sketch).
    pub fn frame(&mut self, an: &Analizador, frames: f32) {
        self.ajustar_ancho();
        let global = an.score_global;
        let ancho = self.ancho;

        let dt = frames / 60.0;
        let [r, g, b] = an.mezcla.tono.map(|v| v * an.mezcla.brillo);
        let mezcla = Color::new(r, g, b, 1.0);
        publicar_color(mezcla);
        self.historial.agregar(aclarar(mezcla, an.destello() * 0.85), dt);
        let historial = &self.historial;

        for o in &mut self.ondas {
            o.z -= VEL_ONDA * dt;
        }
        self.ondas.retain(|o| o.z > Mur::STARTING_Z);
        if an.bombo().hay_golpe() {
            self.ondas.push(Onda { z: Mur::MAX_Z, fuerza: an.bombo().pulso() });
        }
        let ondas = &self.ondas;
        if an.caja().hay_golpe() {
            self.lado = -self.lado;
        }
        if an.platillos().hay_golpe() && self.chispas.len() + CHISPAS <= MAX_CHISPAS {
            for _ in 0..CHISPAS {
                self.chispas.push(Chispa {
                    x: rand::gen_range(0.0, ancho),
                    y: rand::gen_range(0.0, ALTO),
                    z: rand::gen_range(-3500.0, 100.0),
                    tam: rand::gen_range(20.0, 48.0) * (0.5 + 0.5 * an.platillos().pulso()),
                    edad: 0.0,
                });
            }
        }
        for c in &mut self.chispas {
            c.edad += dt;
        }
        self.chispas.retain(|c| c.edad < VIDA_CHISPA);
        if titulo_nuevo(&mut self.pixeles) {
            let textura = Texture2D::from_rgba8(TITULO_ANCHO, TITULO_ALTO, &self.pixeles);
            self.titulo = Some(Titulo { textura, edad: 0.0 });
        }

        // Calma y clímax, 0..1 cada uno; en lo normal los dos valen 0.
        let calma = ((0.35 - an.animo()) / 0.35).clamp(0.0, 1.0);
        let climax = ((an.animo() - 0.7) / 0.3).clamp(0.0, 1.0);
        let ritmo = 1.0 - 0.5 * calma + 0.7 * climax;
        self.reloj += dt;
        // Fondo casi negro, como el del sketch; el destello no lo aclara.
        clear_background(oscurecer(mezcla, 0.04, 255.0));

        // Cámara por defecto de Processing.
        let ojo_z = (ALTO / 2.0) / 30f32.to_radians().tan();
        // Cada golpe la empuja hacia adelante y vuelve sola a su lugar.
        let ojo = vec3(0.0, 0.0, ojo_z - EMPUJON * an.bombo().pulso())
            + vec3((self.reloj * 0.5).sin(), (self.reloj * 0.37).cos(), 0.0) * VAIVEN * calma;
        // Cada caja la inclina, alternando de lado.
        let giro = GIRO * an.caja().pulso() * self.lado;
        set_camera(&Camera3D {
            position: ojo,
            target: Vec3::ZERO,
            up: vec3(giro.sin(), giro.cos(), 0.0),
            fovy: 60f32.to_radians(),
            z_near: ojo_z / 10.0,
            z_far: ojo_z * 10.0,
            ..Default::default()
        });
        // Coordenadas de Processing -> mundo (centrado, y hacia arriba).
        // En el clímax el túnel se curva, más cuanto más lejos.
        let rumbo = vec2((self.reloj * 0.6).cos(), (self.reloj * 0.43).sin() * 0.6) * CURVA * climax;
        let p = |x: f32, y: f32, z: f32| {
            let d = rumbo * (z / 10000.0).powi(2);
            vec3(x - ancho / 2.0 + d.x, ALTO / 2.0 - y + d.y, z)
        };

        // --- Cubos ----------------------------------------------------------
        let mut caras = Lote::default();
        let mut trazos = Trazos::new(ojo, ojo_z);
        // strokeWeight(1 + scoreGlobal/300), con tope para que no se empaste.
        let grosor_cubo = (1.0 + global / 300.0).min(3.0);
        for (i, c) in self.cubos.iter_mut().enumerate() {
            let intensidad = an.banda(i);
            let borde = rgb(255.0, 255.0, 255.0, 150.0 - 20.0 * intensidad);

            c.suma_rot += intensidad * (c.rot / 1000.0) * frames;
            let lado = 100.0 + intensidad / 2.0;
            let modelo = Mat4::from_scale_rotation_translation(
                Vec3::splat(lado),
                Quat::from_euler(EulerRot::XYZ, c.suma_rot.x, c.suma_rot.y, c.suma_rot.z),
                p(c.x, c.y, c.z),
            );
            let v: [Vec3; 8] = std::array::from_fn(|k| {
                let s = |bit: usize| if k & bit != 0 { 0.5 } else { -0.5 };
                modelo.transform_point3(vec3(s(1), s(2), s(4)))
            });
            caras.cubo(&v, c.color(historial.en(c.z)));
            if borde.a > 0.0 {
                for (a, b) in ARISTAS {
                    trazos.linea(v[a], v[b], grosor_cubo, borde);
                }
            }

            c.z += (1.0 + intensidad / 5.0 + (global / 150.0).powi(2)) * ritmo * frames;
            if c.z >= Cubo::MAX_Z {
                c.x = rand::gen_range(0.0, ancho);
                c.y = rand::gen_range(0.0, ALTO);
                c.z = Cubo::STARTING_Z;
                c.matiz = Cubo::matiz_al_azar();
                c.brillo = rand::gen_range(0.7, 1.1);
            }
        }
        caras.dibujar();

        // --- Líneas de los costados ----------------------------------------
        let dist = -25.0;
        let height_mult = 2.0;
        // El sketch usa 1 + scoreGlobal/100, que con música fuerte pasa de 15 px.
        let grosor = (1.0 + global / 600.0).min(2.5);
        let mut anterior = an.banda(0);
        for i in 1..SPEC {
            // (i/50) es división entera en el sketch.
            let banda = an.banda(i) * (1 + i / 50) as f32;
            let mut color = aclarar(historial.en(dist * i as f32), 0.25);
            color.a = (1.0 - i as f32 / 255.0).max(0.0);
            if color.a > 0.0 {
                let (pa, pb) = (anterior * height_mult, banda * height_mult);
                let (z0, z1) = (dist * (i - 1) as f32, dist * i as f32);
                let (w, h) = (ancho, ALTO);
                let lineas = [
                    // inférieure gauche
                    ((0.0, h - pa), (0.0, h - pb)),
                    ((pa, h), (pb, h)),
                    ((0.0, h - pa), (pb, h)),
                    // supérieure gauche
                    ((0.0, pa), (0.0, pb)),
                    ((pa, 0.0), (pb, 0.0)),
                    ((0.0, pa), (pb, 0.0)),
                    // inférieure droite
                    ((w, h - pa), (w, h - pb)),
                    ((w - pa, h), (w - pb, h)),
                    ((w, h - pa), (w - pb, h)),
                    // supérieure droite
                    ((w, pa), (w, pb)),
                    ((w - pa, 0.0), (w - pb, 0.0)),
                    ((w, pa), (w - pb, 0.0)),
                ];
                for ((x0, y0), (x1, y1)) in lineas {
                    trazos.linea(p(x0, y0, z0), p(x1, y1, z1), grosor, color);
                }
            }
            anterior = banda;
        }

        // --- Onda de choque: un marco de luz sobre los bordes del túnel -------
        for o in ondas {
            let cerca = 1.0 - o.z / Mur::STARTING_Z;
            let mut color = aclarar(historial.en(o.z), 0.5);
            color.a = (o.fuerza * cerca).clamp(0.0, 1.0);
            // Más fino a lo lejos, como si tuviera un grosor real.
            let px = 10.0 * ojo_z / (ojo_z - o.z);
            let e = [(0.0, 0.0), (ancho, 0.0), (ancho, ALTO), (0.0, ALTO)].map(|(x, y)| p(x, y, o.z));
            for k in 0..4 {
                trazos.linea(e[k], e[(k + 1) % 4], px.max(1.5), color);
            }
        }

        // --- Chispas ---------------------------------------------------------
        for c in &self.chispas {
            let vida = 1.0 - c.edad / VIDA_CHISPA;
            let mut color = aclarar(historial.en(c.z), 0.7);
            color.a = vida;
            let r = c.tam * (0.4 + 0.6 * vida);
            trazos.linea(p(c.x - r, c.y, c.z), p(c.x + r, c.y, c.z), 3.5, color);
            trazos.linea(p(c.x, c.y - r, c.z), p(c.x, c.y + r, c.z), 3.5, color);
        }
        trazos.dibujar();

        // --- Murs (rectángulos transparentes), del fondo hacia el frente ---
        let bandas_murs = (SPEC as f32 * SPEC_HI) as usize;
        let mut orden: Vec<usize> = (0..self.murs.len()).collect();
        orden.sort_by(|&a, &b| self.murs[a].z.total_cmp(&self.murs[b].z));
        for i in orden {
            let m = &mut self.murs[i];
            let intensidad = an.banda(i % bandas_murs).min(100.0);
            let niebla = 255.0 + m.z / 25.0;
            let centro = p(m.x, m.y, m.z);
            // 0..1 según qué tan cerca pasa una onda de choque.
            let luz = ondas
                .iter()
                .map(|o| o.fuerza * (1.0 - (m.z - o.z).abs() / HALO_ONDA).max(0.0))
                .fold(0.0, f32::max);
            let color = aclarar(historial.en(m.z), luz * 0.35);

            // Banda que crece con la intensidad.
            let a1 = ((global - 5.0) / 1000.0) * niebla;
            if a1 > 0.0 {
                let tam = vec3(m.size_x * intensidad / 100.0, m.size_y * intensidad / 100.0, 20.0);
                draw_cube(centro, tam, None, oscurecer(color, 1.0, a1));
            }
            // Banda de tamaño fijo.
            let a2 = (global / 5000.0 + luz * 0.5) * niebla;
            if a2 > 0.0 {
                let tam = vec3(m.size_x, m.size_y, 10.0);
                draw_cube(centro, tam, None, oscurecer(color, 0.75 + 0.25 * luz, a2));
            }

            m.z += (global / 150.0).powi(2) * ritmo * frames;
            if m.z >= Mur::MAX_Z {
                m.z = Mur::STARTING_Z;
            }
        }

        // --- Título: al final, para que nada lo tape ---------------------------
        if let Some(t) = &mut self.titulo {
            t.edad += dt;
            let (z, alfa) = t.trayecto();
            let w = (ancho * 1.05).min(1750.0);
            let h = w * TITULO_ALTO as f32 / TITULO_ANCHO as f32;
            let (x, y) = (ancho / 2.0, ALTO * 0.4);
            let mut color = aclarar(mezcla, 0.75);
            color.a = alfa.clamp(0.0, 1.0);
            let v = |dx: f32, dy: f32| {
                Vertex::new2(p(x + dx * w, y + dy * h, z), vec2(dx + 0.5, dy + 0.5), color)
            };
            // Sin prueba de profundidad: los cubos cercanos no deben cortarlo.
            unsafe { get_internal_gl() }.quad_gl.depth_test(false);
            draw_mesh(&Mesh {
                vertices: vec![v(-0.5, -0.5), v(0.5, -0.5), v(0.5, 0.5), v(-0.5, 0.5)],
                indices: vec![0, 1, 2, 0, 2, 3],
                texture: Some(t.textura.clone()),
            });
            if t.edad >= DURA_TITULO {
                self.titulo = None;
            }
        }

        set_default_camera();

        #[cfg(not(target_arch = "wasm32"))]
        draw_text(
            "modo escritorio: senal sintetica (en la web se usa tu musica)",
            12.0,
            24.0,
            22.0,
            Color::new(1.0, 1.0, 1.0, 0.5),
        );
    }

    /// Si cambia la proporción de la ventana, reubica los muros laterales.
    fn ajustar_ancho(&mut self) {
        let nuevo = ancho_virtual();
        if (nuevo - self.ancho).abs() < 0.5 {
            return;
        }
        for (i, m) in self.murs.iter_mut().enumerate() {
            match i % 4 {
                0 => {}
                1 => m.x = nuevo,
                _ => {
                    m.x = nuevo / 2.0;
                    m.size_x = nuevo;
                }
            }
        }
        for c in &mut self.cubos {
            c.x *= nuevo / self.ancho;
        }
        self.ancho = nuevo;
    }
}

fn ancho_virtual() -> f32 {
    ALTO * screen_width() / screen_height().max(1.0)
}

/// Aristas de un cubo cuyos vértices se indexan con bits (x=1, y=2, z=4).
const ARISTAS: [(usize, usize); 12] = [
    (0, 1), (2, 3), (4, 5), (6, 7),
    (0, 2), (1, 3), (4, 6), (5, 7),
    (0, 4), (1, 5), (2, 6), (3, 7),
];

/// Índices máximos por draw call de macroquad (draw_call_index_capacity = 5000);
/// draw_mesh recorta lo que pase de eso.
const MAX_INDICES: usize = 4998;

/// Quads acumulados en mallas que caben en un draw call cada una.
#[derive(Default)]
struct Lote {
    mallas: Vec<Mesh>,
}

impl Lote {
    fn malla(&mut self) -> &mut Mesh {
        let llena = self.mallas.last().is_none_or(|m| m.indices.len() + 6 > MAX_INDICES);
        if llena {
            self.mallas.push(Mesh { vertices: Vec::new(), indices: Vec::new(), texture: None });
        }
        self.mallas.last_mut().unwrap()
    }

    fn quad(&mut self, v: [Vec3; 4], color: Color) {
        let m = self.malla();
        let base = m.vertices.len() as u16;
        m.vertices.extend(v.iter().map(|&p| Vertex::new2(p, Vec2::ZERO, color)));
        m.indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    fn cubo(&mut self, v: &[Vec3; 8], color: Color) {
        const CARAS: [[usize; 4]; 6] = [
            [0, 1, 3, 2], [4, 5, 7, 6], [0, 1, 5, 4],
            [2, 3, 7, 6], [0, 2, 6, 4], [1, 3, 7, 5],
        ];
        for c in CARAS {
            self.quad([v[c[0]], v[c[1]], v[c[2]], v[c[3]]], color);
        }
    }

    fn dibujar(&self) {
        for m in &self.mallas {
            draw_mesh(m);
        }
    }
}

/// Líneas con grosor en píxeles (strokeWeight), como cintas que miran a la cámara.
struct Trazos {
    lote: Lote,
    ojo: Vec3,
    ojo_z: f32,
}

impl Trazos {
    fn new(ojo: Vec3, ojo_z: f32) -> Self {
        Self { lote: Lote::default(), ojo, ojo_z }
    }

    fn linea(&mut self, a: Vec3, b: Vec3, px: f32, color: Color) {
        let dir = b - a;
        let lado = dir.cross((a + b) * 0.5 - self.ojo).normalize_or_zero();
        if lado == Vec3::ZERO {
            return;
        }
        // A distancia ojo_z, 1 unidad = 1 px virtual; se escala con la distancia.
        // Además se acerca un poco a la cámara para que no quede tapada por las caras.
        let preparar = |q: Vec3| {
            let hacia_ojo = self.ojo - q;
            let d = hacia_ojo.length();
            (q + hacia_ojo * 0.004, px * 0.5 * d / self.ojo_z)
        };
        let (a, ma) = preparar(a);
        let (b, mb) = preparar(b);
        self.lote.quad([a - lado * ma, a + lado * ma, b + lado * mb, b - lado * mb], color);
    }

    fn dibujar(&self) {
        self.lote.dibujar();
    }
}
