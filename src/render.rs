//! El escenario en la tarjeta gráfica: texturas, geometría fija en búferes
//! propios y el mapa de sombras del sol.

use deia::geo::{m, sun_dir, Geo};
use deia::math::*;
use deia::shader;
use deia::world::{arid, snowy, Aabb, BURGUNDY, LAKE, LENINGRAD, MERE, PAMPLONA, RHINE, ROSTOV, STATION};
use macroquad::miniquad::*;
use macroquad::prelude::{get_internal_gl, Mat4, Texture2D, Vec3};

pub const SHADOW_SIZE: u32 = 4096;
/// Nombres de las texturas en el sombreador, en orden, y sus archivos.
pub const TEXTURES: [&str; 11] = ["Ashlar", "Plaster", "Stone", "Cobble", "Dirt", "Grass", "Slate", "Wood", "Atlas", "Sky", "Shadow"];
/// Textura de los soldados: solo para lo que se mueve
pub const SOLDIER: &str = "Soldier";
pub const WEAPON: &str = "Weapon";
/// Las que usa lo que se mueve (macroquad admite pocas por material)
pub const DYNAMIC: [usize; 6] = [0, 4, 7, 8, 9, 10];
const FILES: [&[u8]; 23] = [
    include_bytes!("../assets/texturas/silleria.jpg"),
    include_bytes!("../assets/texturas/revoco.jpg"),
    include_bytes!("../assets/texturas/mamposteria.jpg"),
    include_bytes!("../assets/texturas/adoquin.jpg"),
    include_bytes!("../assets/texturas/tierra.jpg"),
    include_bytes!("../assets/texturas/cesped.jpg"),
    include_bytes!("../assets/texturas/pizarra.jpg"),
    include_bytes!("../assets/texturas/madera.jpg"),
    include_bytes!("../assets/texturas/atlas.png"),
    include_bytes!("../assets/texturas/cielo.jpg"),
    include_bytes!("../assets/texturas/cal.jpg"),
    include_bytes!("../assets/texturas/arena.jpg"),
    include_bytes!("../assets/texturas/nieve.jpg"),
    include_bytes!("../assets/texturas/ladrillo.jpg"),
    include_bytes!("../assets/texturas/tejas.jpg"),
    include_bytes!("../assets/texturas/atlas_otono.png"),
    include_bytes!("../assets/texturas/ladrillo_fino.jpg"),
    include_bytes!("../assets/texturas/teja.jpg"),
    include_bytes!("../assets/texturas/atlas_euskal.png"),
    include_bytes!("../assets/texturas/zigzag.jpg"),
    include_bytes!("../assets/texturas/atlas_lago.png"),
    include_bytes!("../assets/texturas/soldados.jpg"),
    include_bytes!("../assets/texturas/materiales.png"),
];

#[repr(C)]
struct SVertex {
    pos: [f32; 3],
    nrm: [u16; 4],
    uv: [u16; 4],
    color: [u8; 4],
}

#[repr(C)]
struct Uniforms {
    view_proj: Mat4,
    sun_proj: Mat4,
    sun: Vec3,
    cam: Vec3,
    time: f32,
    mood: Vec3,
}

struct Tile {
    bounds: Aabb,
    bind: Bindings,
    /// Cuántos índices hay, en este orden: sacos de cerca, lo macizo, sacos de lejos y
    /// recortes (hojas, hierba, rótulos)
    parts: [i32; 4],
}

/// Metros a partir de los que los sacos se dibujan con menos caras (menos de un píxel de diferencia)
const SACK_LOD: f32 = 18.0;

impl Tile {
    /// Primer índice y cantidad de lo macizo, con los sacos de cerca o los de lejos.
    fn solid(&self, close: bool) -> (i32, i32) {
        let [near, common, far, _] = self.parts;
        if close { (0, near + common) } else { (near, common + far) }
    }

    fn leaf(&self) -> (i32, i32) {
        (self.parts[..3].iter().sum(), self.parts[3])
    }
}

pub struct Town {
    /// Lo macizo y los recortes
    solid: Pipeline,
    leaf: Pipeline,
    depth: Pipeline,
    shadow_pass: RenderPass,
    tiles: Vec<Tile>,
    /// Texturas en el orden de `TEXTURES`
    pub textures: Vec<Texture2D>,
    /// Cal y arena: en el desierto van en vez del revoco y de tierra y hierba
    desert: [Texture2D; 2],
    /// Nieve por hierba y ladrillo por mampostería, en Stalingrado
    snow: Texture2D,
    brick: Texture2D,
    /// Tejas esmaltadas y hojas de otoño, en Borgoña
    roof: Texture2D,
    autumn: Texture2D,
    /// Ladrillo de pisos, teja curva y rótulos en euskera, en Barañáin y Pamplona
    flats: Texture2D,
    /// Adoquín en zigzag y atlas con las hojas sin color, del lago de Barañáin
    park: [Texture2D; 2],
    clay: Texture2D,
    basque: Texture2D,
    /// Luz: (amanecer, invierno, nieve posada)
    pub mood: Vec3,
    /// Lo nublado que es el mapa sin que llueva
    pub overcast: f32,
    pub soldier: Texture2D,
    pub weapon: Texture2D,
    pub sun_proj: Mat4,
}

/// Vista ortográfica desde el sol que abarca todo el mapa.
fn sun_matrix() -> Mat4 {
    let s = sun_dir();
    let d = Vec3::new(s.x, s.y, s.z);
    let view = Mat4::look_at_rh(d * 150.0, Vec3::ZERO, Vec3::Y);
    Mat4::orthographic_rh_gl(-96.0, 96.0, -72.0, 72.0, 10.0, 290.0) * view
}

/// Filtro anisótropo: el suelo que se aleja sigue enseñando sus losas. La tarjeta que no lo
/// tenga da un error que nadie mira y se queda como estaba.
fn sharpen(ctx: &mut dyn RenderingBackend, t: TextureId) {
    use macroquad::miniquad::gl::*;
    // miniquad no trae estos dos nombres
    const MAX_ANISOTROPY: GLenum = 0x84FE;
    const GL_TEXTURE_BINDING_2D: GLenum = 0x8069;
    unsafe {
        let RawId::OpenGl(id) = ctx.texture_raw_id(t);
        // Se deja puesta la que había: miniquad lleva la cuenta y no la volvería a poner
        let mut old = 0;
        glGetIntegerv(GL_TEXTURE_BINDING_2D, &mut old);
        glBindTexture(GL_TEXTURE_2D, id);
        glTexParameteri(GL_TEXTURE_2D, MAX_ANISOTROPY, 8);
        glBindTexture(GL_TEXTURE_2D, old as _);
        glGetError();
    }
}

fn load_textures(ctx: &mut dyn RenderingBackend) -> Vec<Texture2D> {
    // Cada imagen se descomprime en su hilo
    let images: Vec<image::RgbaImage> = std::thread::scope(|s| {
        let jobs: Vec<_> = FILES.iter().map(|f| s.spawn(|| image::load_from_memory(f).expect("textura del juego dañada").to_rgba8())).collect();
        jobs.into_iter().map(|j| j.join().expect("textura del juego dañada")).collect()
    });
    images
        .into_iter()
        .enumerate()
        .map(|(k, im)| {
            let t = ctx.new_texture_from_rgba8(im.width() as u16, im.height() as u16, &im);
            ctx.texture_set_wrap(t, TextureWrap::Repeat, TextureWrap::Repeat);
            ctx.texture_set_mag_filter(t, FilterMode::Linear);
            // El cielo, sin reducciones: donde el panorama se cierra la tarjeta elegiría la más pequeña
            if TEXTURES.get(k) == Some(&"Sky") {
                ctx.texture_set_min_filter(t, FilterMode::Linear, MipmapFilterMode::None);
            } else {
                ctx.texture_generate_mipmaps(t);
                ctx.texture_set_min_filter(t, FilterMode::Linear, MipmapFilterMode::Linear);
                sharpen(ctx, t);
            }
            Texture2D::from_miniquad_texture(t)
        })
        .collect()
}

/// Calidad de la imagen, de más a menos: muestras por píxel y escala. El
/// juego baja un escalón si el equipo no da más de sí.
pub const QUALITY: [(i32, f32); 5] = [(4, 1.0), (2, 1.0), (1, 1.0), (1, 0.75), (1, 0.55)];

/// Cambia el búfer de profundidad de `pass` (16 bits de serie, que de lejos
/// hace parpadear las fachadas) por uno de 24.
pub fn deepen(pass: RenderPass, w: u32, h: u32, samples: i32) -> u32 {
    use macroquad::miniquad::raw_gl::*;
    let ctx = unsafe { get_internal_gl() }.quad_context;
    let mut id = 0;
    ctx.begin_pass(Some(pass), PassAction::Nothing);
    unsafe {
        glGenRenderbuffers(1, &mut id);
        glBindRenderbuffer(GL_RENDERBUFFER, id);
        // Una sola muestra se pide como 0
        glRenderbufferStorageMultisample(GL_RENDERBUFFER, if samples > 1 { samples } else { 0 }, GL_DEPTH_COMPONENT24, w as _, h as _);
        glFramebufferRenderbuffer(GL_FRAMEBUFFER, GL_DEPTH_ATTACHMENT, GL_RENDERBUFFER, id);
    }
    ctx.end_render_pass();
    id
}

impl Town {
    pub fn new(geos: &[(Aabb, Geo)], map_id: u32) -> Town {
        let gl = unsafe { get_internal_gl() };
        let ctx = gl.quad_context;
        let mut textures = load_textures(ctx);
        let weapon = textures.pop().expect("falta la textura de las armas");
        let soldier = textures.pop().expect("falta la textura de los soldados");
        let leaves = textures.pop().expect("falta el atlas del lago");
        let paving = textures.pop().expect("falta el adoquín en zigzag");
        let basque = textures.pop().expect("falta el atlas en euskera");
        let clay = textures.pop().expect("falta la teja");
        let flats = textures.pop().expect("falta el ladrillo de los pisos");
        let autumn = textures.pop().expect("falta el atlas de otoño");
        let tiles_tex = textures.pop().expect("faltan las tejas");
        let brick = textures.pop().expect("falta el ladrillo");
        let snow = textures.pop().expect("falta la nieve");
        let desert: [Texture2D; 2] = textures.split_off(textures.len() - 2).try_into().expect("faltan las texturas del desierto");
        let attrs = [
            VertexAttribute::new("position", VertexFormat::Float3),
            VertexAttribute::new("normal", VertexFormat::Short4),
            VertexAttribute::new("texcoord", VertexFormat::Short4),
            VertexAttribute::new("color0", VertexFormat::Byte4),
        ];
        let params = PipelineParams { depth_write: true, depth_test: Comparison::LessOrEqual, ..Default::default() };
        let mut pipeline = |vs: &str, fs: &str, images: &[&str], uniforms: Vec<UniformDesc>| {
            let sh = ctx
                .new_shader(
                    ShaderSource::Glsl { vertex: vs, fragment: fs },
                    ShaderMeta { images: images.iter().map(|s| s.to_string()).collect(), uniforms: UniformBlockLayout { uniforms } },
                )
                .unwrap_or_else(|e| panic!("No se pudo compilar el sombreador del escenario: {e}"));
            ctx.new_pipeline(&[BufferLayout::default()], &attrs, sh, params)
        };
        let [solid, leaf] = ["SOLID", "LEAF"].map(|kind| {
            let uniforms = vec![
                UniformDesc::new("ViewProj", UniformType::Mat4),
                UniformDesc::new("SunProj", UniformType::Mat4),
                UniformDesc::new("SunDir", UniformType::Float3),
                UniformDesc::new("CamPos", UniformType::Float3),
                UniformDesc::new("Time", UniformType::Float1),
                UniformDesc::new("Mood", UniformType::Float3),
            ];
            pipeline(&shader::with_sprigs(shader::STATIC_VERTEX), &shader::variant(kind), &TEXTURES, uniforms)
        });
        let depth = pipeline(&shader::with_sprigs(shader::SHADOW_VERTEX), shader::SHADOW_FRAGMENT, &["Atlas"], vec![UniformDesc::new("ViewProj", UniformType::Mat4)]);

        let sun_proj = sun_matrix();
        let tp = |format| TextureParams { width: SHADOW_SIZE, height: SHADOW_SIZE, format, min_filter: FilterMode::Nearest, mag_filter: FilterMode::Nearest, ..Default::default() };
        let color = ctx.new_render_texture(tp(TextureFormat::RGBA8));
        let zbuf = ctx.new_render_texture(tp(TextureFormat::Depth));
        let shadow_pass = ctx.new_render_pass(color, Some(zbuf));
        textures.push(Texture2D::from_miniquad_texture(color));
        let mut town = Town { solid, leaf, depth, shadow_pass, tiles: Vec::new(), textures, desert, snow, brick, roof: tiles_tex, autumn, flats, park: [paving, leaves], clay, basque, mood: Vec3::ZERO, overcast: 0.0, soldier, weapon, sun_proj };
        town.rebuild(geos, map_id);
        town
    }

    /// Sube otro escenario a la tarjeta gráfica y suelta el que hubiera.
    pub fn rebuild(&mut self, geos: &[(Aabb, Geo)], map_id: u32) {
        let gl = unsafe { get_internal_gl() };
        let ctx = gl.quad_context;
        let on = |m: u32| (map_id == m) as u8 as f32;
        // Cielo azul en todos, como en las láminas, menos el atardecer de Sainte-Mère; solo la lluvia lo cubre
        self.mood = Vec3::new(on(MERE) + 0.2 * on(ROSTOV), 0.0, on(STATION) + on(ROSTOV));
        self.overcast = self.mood.y;
        for t in self.tiles.drain(..) {
            ctx.delete_buffer(t.bind.vertex_buffers[0]);
            ctx.delete_buffer(t.bind.index_buffer);
        }
        for (bounds, g) in geos {
            let c = |x: f32| (x.clamp(0.0, 1.0) * 255.0).round() as u8;
            let q = |x: f32| (x.clamp(0.0, 1.0) * 65535.0).round() as u16;
            let n = |x: f32| q(x * 0.5 + 0.5);
            let verts: Vec<SVertex> = g
                .v
                .iter()
                .map(|v| SVertex { pos: [v.p.x, v.p.y, v.p.z], nrm: [n(v.n.x), n(v.n.y), n(v.n.z), if v.m >= m::SACK { m::CLOTH } else { v.m } as u16], uv: [q(v.uv[0]), q(v.uv[1]), q(v.ao), q(-v.sun * 0.25)], color: v.c.map(c) })
                .collect();
            let vb = ctx.new_buffer(BufferType::VertexBuffer, BufferUsage::Immutable, BufferSource::slice(&verts));
            let part = |t: &[u32]| match g.v[t[0] as usize].m {
                m::SACK => 0,
                m::SACK_FAR => 2,
                m::CARD => 3,
                _ => 1,
            };
            let mut index: Vec<u32> = Vec::with_capacity(g.i.len());
            let parts = [0, 1, 2, 3].map(|k| {
                let from = index.len();
                index.extend(g.i.chunks(3).filter(|t| part(t) == k).flatten());
                (index.len() - from) as i32
            });
            let ib = ctx.new_buffer(BufferType::IndexBuffer, BufferUsage::Immutable, BufferSource::slice(&index));
            self.tiles.push(Tile { bounds: *bounds, bind: Bindings { vertex_buffers: vec![vb], index_buffer: ib, images: vec![self.textures[8].raw_miniquad_id()] }, parts });
        }

        // Mapa de sombras: una sola vez, porque el sol y el escenario no se mueven
        ctx.begin_pass(Some(self.shadow_pass), PassAction::clear_color(1.0, 1.0, 1.0, 1.0));
        ctx.apply_pipeline(&self.depth);
        for t in &self.tiles {
            ctx.apply_bindings(&t.bind);
            ctx.apply_uniforms(UniformsSource::table(&self.sun_proj));
            for (from, count) in [t.solid(true), t.leaf()] {
                ctx.draw(from, count, 1);
            }
        }
        ctx.end_render_pass();
        let mut images: Vec<TextureId> = self.textures.iter().map(|t| t.raw_miniquad_id()).collect();
        if arid(map_id) {
            let [lime, sand] = &self.desert;
            for (k, t) in [(1, lime), (4, sand), (5, sand)] {
                images[k] = t.raw_miniquad_id();
            }
        }
        if map_id == BURGUNDY {
            images[6] = self.roof.raw_miniquad_id();
            images[8] = self.autumn.raw_miniquad_id();
        }
        if map_id == LAKE {
            images[1] = self.flats.raw_miniquad_id();
        }
        if matches!(map_id, LAKE | PAMPLONA) {
            images[6] = self.clay.raw_miniquad_id();
            images[8] = self.basque.raw_miniquad_id();
        }
        if map_id == LAKE {
            images[3] = self.park[0].raw_miniquad_id();
            images[8] = self.park[1].raw_miniquad_id();
        }
        if map_id == RHINE {
            images[6] = self.clay.raw_miniquad_id();
        }
        if map_id == LENINGRAD {
            images[8] = self.autumn.raw_miniquad_id();
            images[2] = self.brick.raw_miniquad_id();
        }
        if snowy(map_id) {
            images[2] = self.brick.raw_miniquad_id();
            images[5] = self.snow.raw_miniquad_id();
        }
        for t in &mut self.tiles {
            t.bind.images = images.clone();
        }
    }

    /// Dibuja el escenario en la pasada `pass` (que conserva lo ya dibujado).
    pub fn draw(&self, pass: RenderPass, view_proj: Mat4, eye: V3, time: f32, seen: impl Fn(&Aabb) -> bool) {
        let mut gl = unsafe { get_internal_gl() };
        gl.flush();
        let ctx = gl.quad_context;
        let s = sun_dir();
        let u = Uniforms { view_proj, sun_proj: self.sun_proj, sun: Vec3::new(s.x, s.y, s.z), cam: Vec3::new(eye.x, eye.y, eye.z), time, mood: self.mood };
        ctx.begin_pass(Some(pass), PassAction::Nothing);
        // De cerca a lejos: lo tapado no se pinta dos veces
        let mut order: Vec<&Tile> = self.tiles.iter().filter(|t| seen(&t.bounds)).collect();
        // A la caja, no a su centro: el trozo que se pisa va siempre el primero
        let near = |b: &Aabb| v3(eye.x.clamp(b.min.x, b.max.x), eye.y.clamp(b.min.y, b.max.y), eye.z.clamp(b.min.z, b.max.z)).dist(eye);
        order.sort_by(|a, b| near(&a.bounds).total_cmp(&near(&b.bounds)));
        for (pipe, leaf) in [(&self.solid, false), (&self.leaf, true)] {
            ctx.apply_pipeline(pipe);
            for t in &order {
                let (from, count) = if leaf { t.leaf() } else { t.solid(near(&t.bounds) < SACK_LOD) };
                if count > 0 {
                    ctx.apply_bindings(&t.bind);
                    ctx.apply_uniforms(UniformsSource::table(&u));
                    ctx.draw(from, count, 1);
                }
            }
        }
        ctx.end_render_pass();
    }
}

/// Nombre de la tarjeta gráfica, para el registro.
pub fn graphics_card() -> String {
    use macroquad::miniquad::raw_gl::*;
    // 0x1F01 es GL_RENDERER. SAFETY: devuelve un texto acabado en cero que es del controlador, o nada
    unsafe {
        let p = glGetString(0x1F01);
        if p.is_null() { "gráfica desconocida".into() } else { std::ffi::CStr::from_ptr(p.cast()).to_string_lossy().into_owned() }
    }
}
