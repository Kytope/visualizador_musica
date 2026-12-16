//! Traducción directa de `cubes.pde`.
//!
//! Se trabaja en las coordenadas de Processing (x: 0..width, y: 0..height
//! hacia abajo, z hacia el espectador) sobre una pantalla virtual de 1080 px
//! de alto, con la cámara por defecto de P3D (fov 60°, ojo en
//! z = (height/2)/tan(30°)). Así todas las constantes del sketch valen tal cual.
//! Todo lo que el sketch hace "por frame" se escala por `frames` (dt * 60).

use crate::audio::{Analizador, SPEC, SPEC_HI};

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

    /// El color del sketch, color(scoreLow*0.67, scoreMid*0.67, scoreHi*0.67),
    /// ya saturado, con una variación leve propia de cada cubo: todos son
    /// variantes del mismo color (si el global es blanco, quedan blancos
    /// cálidos, fríos o algo grises).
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

pub struct Escena {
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
        Self { cubos: (0..nb_cubos).map(|_| Cubo::new(ancho)).collect(), murs, ancho }
    }

    /// Avanza y dibuja un frame (el `draw()` del sketch).
    pub fn frame(&mut self, an: &Analizador, frames: f32) {
        self.ajustar_ancho();
        let (low, mid, hi, global) = (an.score_low, an.score_mid, an.score_hi, an.score_global);
        let ancho = self.ancho;

        // background(scoreLow/100, scoreMid/100, scoreHi/100)
        clear_background(rgb(low / 100.0, mid / 100.0, hi / 100.0, 255.0));

        // Cámara por defecto de Processing.
        let ojo_z = (ALTO / 2.0) / 30f32.to_radians().tan();
        set_camera(&Camera3D {
            position: vec3(0.0, 0.0, ojo_z),
            target: Vec3::ZERO,
            up: Vec3::Y,
            fovy: 60f32.to_radians(),
            z_near: ojo_z / 10.0,
            z_far: ojo_z * 10.0,
            ..Default::default()
        });
        let ojo = vec3(0.0, 0.0, ojo_z);
        // Coordenadas de Processing -> mundo (centrado, y hacia arriba).
        let p = |x: f32, y: f32, z: f32| vec3(x - ancho / 2.0, ALTO / 2.0 - y, z);

        // --- Cubos ----------------------------------------------------------
        let mezcla = rgb(low * 0.67, mid * 0.67, hi * 0.67, 255.0);
        publicar_color(mezcla);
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
            caras.cubo(&v, c.color(mezcla));
            if borde.a > 0.0 {
                for (a, b) in ARISTAS {
                    trazos.linea(v[a], v[b], grosor_cubo, borde);
                }
            }

            c.z += (1.0 + intensidad / 5.0 + (global / 150.0).powi(2)) * frames;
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
            let color = rgb(100.0 + low, 100.0 + mid, 100.0 + hi, 255.0 - i as f32);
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

            // Banda que crece con la intensidad.
            let a1 = ((global - 5.0) / 1000.0) * niebla;
            if a1 > 0.0 {
                let tam = vec3(m.size_x * intensidad / 100.0, m.size_y * intensidad / 100.0, 20.0);
                draw_cube(centro, tam, None, rgb(low * 0.67, mid * 0.67, hi * 0.67, a1));
            }
            // Banda de tamaño fijo.
            let a2 = (global / 5000.0) * niebla;
            if a2 > 0.0 {
                let tam = vec3(m.size_x, m.size_y, 10.0);
                draw_cube(centro, tam, None, rgb(low * 0.5, mid * 0.5, hi * 0.5, a2));
            }

            m.z += (global / 150.0).powi(2) * frames;
            if m.z >= Mur::MAX_Z {
                m.z = Mur::STARTING_Z;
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
