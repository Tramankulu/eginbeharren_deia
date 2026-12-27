//! Guardar una repetición en un MP4 que se abre en cualquier parte: H.264 a 720p y AAC.
//!
//! El juego manda cada imagen según la dibuja y apunta qué sonidos pone y cuándo. Aquí, en otro
//! hilo para no frenarlo, se comprime la imagen; al acabar se rehace la mezcla de sonido y se
//! monta el archivo. Las voces de la gente no se graban.

use openh264::encoder::{BitRate, Encoder, EncoderConfig, FrameRate, IntraFramePeriod, RateControlMode, UsageType, VuiConfig};
use openh264::formats::YUVSlices;
use openh264::{OpenH264API, Timestamp};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::sync::{Arc, Mutex};

const RATE: usize = crate::sfx::RATE as usize;
/// Imágenes por segundo, como mucho
pub const FPS: f32 = 30.0;
const HEIGHT: usize = 720;

/// De dónde sale un sonido. Las grabaciones se descomprimen solo si hacen falta.
#[derive(Clone)]
pub enum Source {
    Ogg(&'static [u8]),
    Pcm(Arc<Vec<f32>>),
}

/// Un sonido que ha sonado: cuándo, a qué lado (-1 a 1) y cómo de fuerte.
pub struct Note {
    pub at: f32,
    pub src: Source,
    pub pan: f32,
    pub volume: f32,
    pub looped: bool,
}

enum Msg {
    /// Segundo, ancho, alto y puntos RGBA de abajo arriba
    Frame(f32, usize, usize, Vec<u8>),
    End(Vec<Note>),
}

/// Una grabación en marcha.
pub struct Film {
    to: SyncSender<Msg>,
    result: Arc<Mutex<Option<Result<PathBuf, String>>>>,
    notes: Vec<Note>,
    next: f32,
}

impl Film {
    pub fn start(path: PathBuf) -> Film {
        let (to, from) = sync_channel(8);
        let result = Arc::new(Mutex::new(None));
        let r = result.clone();
        let run = move || {
            let done = record(&from, &path).map(|_| path);
            *r.lock().unwrap() = Some(done);
        };
        if std::thread::Builder::new().name("vídeo".into()).spawn(run).is_err() {
            *result.lock().unwrap() = Some(Err("sin memoria".into()));
        }
        Film { to, result, notes: Vec::new(), next: 0.0 }
    }

    /// ¿Toca una imagen en el segundo `t`?
    pub fn wants(&mut self, t: f32) -> bool {
        if t < self.next {
            return false;
        }
        self.next = (self.next + 1.0 / FPS).max(t + 0.6 / FPS);
        true
    }

    /// Si el otro hilo no da abasto la imagen se pierde: antes eso que frenar el juego.
    pub fn frame(&self, t: f32, w: usize, h: usize, rgba: Vec<u8>) {
        let _ = self.to.try_send(Msg::Frame(t, w, h, rgba));
    }

    pub fn note(&mut self, n: Note) {
        self.notes.push(n);
    }

    /// Acaba la grabación. El resultado aparece en `result` cuando esté escrita.
    pub fn finish(self) -> Arc<Mutex<Option<Result<PathBuf, String>>>> {
        let _ = self.to.send(Msg::End(self.notes));
        self.result
    }
}

/// Carpeta de vídeos de la persona, con un nombre que aún no exista.
pub fn new_path(kind: &str) -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })?);
    let named = if cfg!(windows) {
        None
    } else {
        // En Ubuntu la carpeta se llama según el idioma
        let out = std::process::Command::new("xdg-user-dir").arg("VIDEOS").output().ok();
        out.and_then(|o| String::from_utf8(o.stdout).ok()).map(|s| PathBuf::from(s.trim())).filter(|p| p.is_absolute() && *p != home)
    };
    let dir = named.unwrap_or_else(|| home.join("Videos")).join("Eginbeharraren deia");
    std::fs::create_dir_all(&dir).ok()?;
    (1..10_000).map(|k| dir.join(format!("{kind}-{k:03}.mp4"))).find(|p| !p.exists())
}

struct Sample {
    data: Vec<u8>,
    at: f32,
    key: bool,
}

fn record(from: &Receiver<Msg>, path: &Path) -> Result<(), String> {
    let mut enc: Option<(Encoder, usize, usize)> = None;
    let (mut frames, mut params): (Vec<Sample>, [Vec<u8>; 2]) = Default::default();
    let mut start = None;
    let notes = loop {
        match from.recv() {
            // El juego se ha cerrado a medias
            Err(_) => return Err("interrumpido".into()),
            Ok(Msg::End(n)) => break n,
            Ok(Msg::Frame(t, w, h, rgba)) => {
                if w < 2 || h < 2 || rgba.len() < w * h * 4 {
                    continue;
                }
                let (e, ow, oh) = match &mut enc {
                    Some(e) => e,
                    None => {
                        let oh = h.min(HEIGHT) & !1;
                        let ow = (w * oh / h).clamp(2, 3840) & !1;
                        let conf = EncoderConfig::new()
                            .usage_type(UsageType::CameraVideoRealTime)
                            .bitrate(BitRate::from_bps(9_000_000))
                            .max_frame_rate(FrameRate::from_hz(FPS))
                            .rate_control_mode(RateControlMode::Bitrate)
                            .skip_frames(true)
                            .intra_frame_period(IntraFramePeriod::from_num_frames(60))
                            .vui(VuiConfig::bt709());
                        let e = Encoder::with_api_config(OpenH264API::from_source(), conf).map_err(|e| e.to_string())?;
                        enc.insert((e, ow, oh))
                    }
                };
                let yuv = to_yuv(&rgba, w, h, *ow, *oh);
                let (n, q) = (*ow * *oh, *ow * *oh / 4);
                let slices = YUVSlices::new((&yuv[..n], &yuv[n..n + q], &yuv[n + q..]), (*ow, *oh), (*ow, *ow / 2, *ow / 2));
                let t0 = *start.get_or_insert(t);
                let bits = e.encode_at(&slices, Timestamp::from_millis(((t - t0) * 1000.0) as u64)).map_err(|e| e.to_string())?.to_vec();
                let mut s = Sample { data: Vec::new(), at: t - t0, key: false };
                for nal in nals(&bits) {
                    match nal[0] & 31 {
                        7 => params[0] = nal.to_vec(),
                        8 => params[1] = nal.to_vec(),
                        kind => {
                            s.key |= kind == 5;
                            s.data.extend((nal.len() as u32).to_be_bytes());
                            s.data.extend(nal);
                        }
                    }
                }
                if !s.data.is_empty() {
                    frames.push(s);
                }
            }
        }
    };
    let (Some((_, w, h)), Some(last), true) = (enc, frames.last(), !params[1].is_empty()) else { return Err("no hay imágenes".into()) };
    let long = last.at + 1.0 / FPS;
    let sound = encode_sound(&mix(&notes, start.unwrap_or(0.0), long))?;
    let file = mp4(&frames, &params, (w, h), long, &sound);
    // Con otro nombre hasta que esté entero: un vídeo a medias no se abre
    let part = path.with_extension("part");
    std::fs::write(&part, file).and_then(|_| std::fs::rename(&part, path)).map_err(|e| e.to_string())
}

/// Trozos de H.264 entre marcas de comienzo.
fn nals(b: &[u8]) -> Vec<&[u8]> {
    let starts: Vec<usize> = (0..b.len().saturating_sub(3)).filter(|&i| b[i..i + 3] == [0, 0, 1]).collect();
    (0..starts.len())
        .map(|k| {
            let end = starts.get(k + 1).map_or(b.len(), |&e| if b[e - 1] == 0 { e - 1 } else { e });
            &b[starts[k] + 3..end]
        })
        .filter(|n| !n.is_empty())
        .collect()
}

/// De RGBA de abajo arriba a I420 (BT.709), reduciendo si hace falta: la media de lo que cubre cada punto.
fn to_yuv(rgba: &[u8], w: usize, h: usize, ow: usize, oh: usize) -> Vec<u8> {
    let span = |k: usize, from: usize, to: usize| (k * from / to, ((k + 1) * from).div_ceil(to).min(from));
    let cols: Vec<(usize, usize)> = (0..ow).map(|x| span(x, w, ow)).collect();
    let mut rgb = vec![[0i32; 3]; ow * oh];
    for y in 0..oh {
        let (y0, y1) = span(y, h, oh);
        for (x, &(x0, x1)) in cols.iter().enumerate() {
            let mut sum = [0i32; 3];
            for sy in y0..y1 {
                let row = (h - 1 - sy) * w * 4;
                for p in rgba[row + x0 * 4..row + x1 * 4].chunks_exact(4) {
                    for c in 0..3 {
                        sum[c] += p[c] as i32;
                    }
                }
            }
            let n = ((y1 - y0) * (x1 - x0)) as i32;
            rgb[y * ow + x] = sum.map(|s| s / n);
        }
    }
    let mut out = Vec::with_capacity(ow * oh * 3 / 2);
    out.extend(rgb.iter().map(|[r, g, b]| (((47 * r + 157 * g + 16 * b + 128) >> 8) + 16) as u8));
    for k in [[-26, -86, 112], [112, -102, -10]] {
        for y in (0..oh).step_by(2) {
            for x in (0..ow).step_by(2) {
                let p = [y * ow + x, y * ow + x + 1, (y + 1) * ow + x, (y + 1) * ow + x + 1].map(|i| rgb[i]);
                let s: i32 = p.iter().map(|c| k[0] * c[0] + k[1] * c[1] + k[2] * c[2]).sum();
                out.push((((s + 512) >> 10) + 128).clamp(0, 255) as u8);
            }
        }
    }
    out
}

/// Rehace la mezcla: cada sonido en su momento y a su lado. Dos canales, uno detrás de otro.
fn mix(notes: &[Note], start: f32, long: f32) -> [Vec<f32>; 2] {
    let n = (long * RATE as f32) as usize;
    let mut out = [vec![0f32; n], vec![0f32; n]];
    let mut known: Vec<(*const u8, Vec<f32>)> = Vec::new();
    for note in notes {
        let pcm: &[f32] = match &note.src {
            Source::Pcm(p) => p,
            Source::Ogg(o) => {
                let k = known.iter().position(|k| k.0 == o.as_ptr()).unwrap_or_else(|| {
                    known.push((o.as_ptr(), crate::grabado::muestras(o)));
                    known.len() - 1
                });
                &known[k].1
            }
        };
        if pcm.is_empty() {
            continue;
        }
        let a = (note.pan.clamp(-1.0, 1.0) + 1.0) * std::f32::consts::FRAC_PI_4;
        // En el centro, a pleno volumen por los dos lados, como en el juego
        let gains = [a.cos(), a.sin()].map(|g| (g * std::f32::consts::SQRT_2).min(1.0) * note.volume);
        let from = ((note.at - start) * RATE as f32) as i64;
        let len = if note.looped { n as i64 } else { pcm.len() as i64 };
        for i in 0..len {
            let Ok(at) = usize::try_from(from + i) else { continue };
            if at >= n {
                break;
            }
            let x = pcm[i as usize % pcm.len()];
            out[0][at] += x * gains[0];
            out[1][at] += x * gains[1];
        }
    }
    // Muchos disparos a la vez no se recortan de golpe, y el final no se corta en seco
    for c in &mut out {
        for (i, x) in c.iter_mut().enumerate() {
            *x = x.tanh() * ((n - i) as f32 / (RATE as f32 * 0.25)).min(1.0);
        }
    }
    out
}

struct Sound {
    config: Vec<u8>,
    units: Vec<Vec<u8>>,
    priming: u32,
}

fn encode_sound(pcm: &[Vec<f32>; 2]) -> Result<Sound, String> {
    let mut e = ruaac::AacEncoder::new(&ruaac::EncoderOptions::new(RATE as u32, 2).bitrate(160_000)).map_err(|e| e.to_string())?;
    let mut s = Sound { config: e.config().to_bytes().to_vec(), units: Vec::new(), priming: 0 };
    let mut au = Vec::new();
    for from in (0..pcm[0].len()).step_by(1024) {
        let mut f = vec![0f32; 2048];
        for c in 0..2 {
            let part = &pcm[c][from..(from + 1024).min(pcm[c].len())];
            f[c * 1024..c * 1024 + part.len()].copy_from_slice(part);
        }
        if e.encode(&f, &mut au).map_err(|e| e.to_string())? {
            s.units.push(au.clone());
        }
    }
    while e.finish(&mut au).map_err(|e| e.to_string())? {
        s.units.push(au.clone());
    }
    s.priming = e.priming() as u32;
    Ok(s)
}

// ----------------------------------------------------------------------
// El archivo MP4 (ISO/IEC 14496-12): cajas con su tamaño y su nombre
// ----------------------------------------------------------------------

/// Una caja: tamaño, nombre y lo de dentro.
fn atom(name: &[u8; 4], parts: &[&[u8]]) -> Vec<u8> {
    let len: usize = 8 + parts.iter().map(|p| p.len()).sum::<usize>();
    let mut v = (len as u32).to_be_bytes().to_vec();
    v.extend(name);
    parts.iter().for_each(|p| v.extend(*p));
    v
}

fn be(v: &[u32]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_be_bytes()).collect()
}

const MATRIX: [u32; 9] = [0x10000, 0, 0, 0, 0x10000, 0, 0, 0, 0x4000_0000];
/// Pasos por segundo del reloj de la imagen y del archivo
const CLOCK: u32 = 90_000;

struct Track {
    id: u32,
    size: (usize, usize),
    scale: u32,
    /// Lo que dura cada muestra
    times: Vec<u32>,
    sizes: Vec<u32>,
    keys: Option<Vec<u32>>,
    /// Descripción del formato (`avc1` o `mp4a`)
    kind: Vec<u8>,
    /// Muestras del principio que no se oyen
    skip: u32,
    long: u32,
}

impl Track {
    fn atom(&self, offset: u32) -> Vec<u8> {
        let video = self.keys.is_some();
        let total: u32 = self.times.iter().sum();
        let volume = if video { 0 } else { 0x0100_0000 };
        let mut head = be(&[7, 0, 0, self.id, 0, self.long, 0, 0, 0, volume]);
        head.extend(be(&MATRIX));
        head.extend(be(&[(self.size.0 as u32) << 16, (self.size.1 as u32) << 16]));
        let edit = atom(b"edts", &[&atom(b"elst", &[&be(&[0, 1, self.long, self.skip, 0x10000])])]);
        let mdhd = atom(b"mdhd", &[&be(&[0, 0, 0, self.scale, total, 0x55C4_0000])]);
        let hdlr = atom(b"hdlr", &[&be(&[0, 0]), if video { b"vide" } else { b"soun" }, &[0; 12], b"deia\0"]);
        let mhd = if video { atom(b"vmhd", &[&be(&[1, 0, 0])]) } else { atom(b"smhd", &[&be(&[0, 0])]) };
        let dinf = atom(b"dinf", &[&atom(b"dref", &[&be(&[0, 1]), &atom(b"url ", &[&be(&[1])])])]);
        // Duraciones iguales seguidas, juntas
        let mut runs: Vec<[u32; 2]> = Vec::new();
        for &t in &self.times {
            match runs.last_mut() {
                Some(r) if r[1] == t => r[0] += 1,
                _ => runs.push([1, t]),
            }
        }
        let n = self.sizes.len() as u32;
        let stts = atom(b"stts", &[&be(&[0, runs.len() as u32]), &be(&runs.concat())]);
        let stss = self.keys.as_ref().map_or(Vec::new(), |k| atom(b"stss", &[&be(&[0, k.len() as u32]), &be(k)]));
        let stbl = atom(
            b"stbl",
            &[
                &atom(b"stsd", &[&be(&[0, 1]), &self.kind]),
                &stts,
                &stss,
                &atom(b"stsc", &[&be(&[0, 1, 1, n, 1])]),
                &atom(b"stsz", &[&be(&[0, 0, n]), &be(&self.sizes)]),
                &atom(b"stco", &[&be(&[0, 1, offset])]),
            ],
        );
        atom(b"trak", &[&atom(b"tkhd", &[&head]), &edit, &atom(b"mdia", &[&mdhd, &hdlr, &atom(b"minf", &[&mhd, &dinf, &stbl])])])
    }
}

fn mp4(frames: &[Sample], [sps, pps]: &[Vec<u8>; 2], size: (usize, usize), long: f32, sound: &Sound) -> Vec<u8> {
    let ticks = |t: f32| (t * CLOCK as f32).round() as u32;
    let ends = frames.iter().skip(1).map(|f| f.at).chain([long]);
    let len16 = |b: &[u8]| (b.len() as u16).to_be_bytes();
    let avcc = atom(b"avcC", &[&[1, sps[1], sps[2], sps[3], 0xFF, 0xE1], &len16(sps), sps, &[1], &len16(pps), pps]);
    let wh = [(size.0 as u16).to_be_bytes(), (size.1 as u16).to_be_bytes()].concat();
    let avc1 = atom(b"avc1", &[&[0, 0, 0, 0, 0, 0, 0, 1], &[0; 16], &wh, &be(&[0x48_0000, 0x48_0000, 0]), &[0, 1], &[0; 32], &[0, 24, 0xFF, 0xFF], &avcc]);
    // Descriptores de MPEG-4: cada uno con su etiqueta y su tamaño
    let tag = |t: u8, body: Vec<u8>| [vec![t, body.len() as u8], body].concat();
    let decoder = tag(4, [vec![0x40, 0x15, 0, 0, 0], be(&[192_000, 160_000]), tag(5, sound.config.clone())].concat());
    let esds = atom(b"esds", &[&be(&[0]), &tag(3, [vec![0, 2, 0], decoder, tag(6, vec![2])].concat())]);
    let mp4a = atom(b"mp4a", &[&[0, 0, 0, 0, 0, 0, 0, 1], &[0; 8], &[0, 2, 0, 16, 0, 0, 0, 0], &((RATE as u32) << 16).to_be_bytes(), &esds]);
    let video = Track {
        id: 1,
        size,
        scale: CLOCK,
        times: frames.iter().zip(ends).map(|(f, e)| ticks(e) - ticks(f.at)).collect(),
        sizes: frames.iter().map(|f| f.data.len() as u32).collect(),
        keys: Some((1..).zip(frames).filter(|(_, f)| f.key).map(|(k, _)| k).collect()),
        kind: avc1,
        skip: 0,
        long: ticks(long),
    };
    let audio = Track {
        id: 2,
        size: (0, 0),
        scale: RATE as u32,
        times: vec![1024; sound.units.len()],
        sizes: sound.units.iter().map(|u| u.len() as u32).collect(),
        keys: None,
        kind: mp4a,
        skip: sound.priming,
        long: ticks(long),
    };
    let ftyp = atom(b"ftyp", &[b"isom", &be(&[0x200]), b"isomiso2avc1mp41"]);
    let mvhd = atom(b"mvhd", &[&be(&[0, 0, 0, CLOCK, ticks(long), 0x10000, 0x0100_0000, 0, 0]), &be(&MATRIX), &[0; 24], &be(&[3])]);
    // El índice va delante, para que se pueda ver mientras se descarga; su tamaño no depende de los sitios
    let moov = |at: u32| atom(b"moov", &[&mvhd, &video.atom(at), &audio.atom(at + video.sizes.iter().sum::<u32>())]);
    let at = (ftyp.len() + moov(0).len() + 8) as u32;
    let (pictures, sounds): (Vec<&[u8]>, Vec<&[u8]>) = (frames.iter().map(|f| &f.data[..]).collect(), sound.units.iter().map(|u| &u[..]).collect());
    [ftyp, moov(at), atom(b"mdat", &[pictures, sounds].concat())].concat()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Una película de dos segundos: se escribe entera y con las cajas en su sitio.
    #[test]
    fn se_graba_un_mp4() {
        let dir = std::env::temp_dir().join(format!("deia-video-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("prueba.mp4");
        let mut f = Film::start(path.clone());
        let (w, h) = (1366, 769);
        for k in 0..60 {
            let t = 5.0 + k as f32 / FPS;
            assert!(f.wants(t));
            // Rojo arriba, azul abajo y una raya blanca que se mueve
            let px = |x: usize, y: usize| if x / 20 == k { [255, 255, 255, 255] } else if y > h / 2 { [220, 30, 30, 255] } else { [30, 30, 220, 255] };
            let img = (0..w * h).flat_map(|i| px(i % w, i / w)).collect();
            // En la prueba no se pierde ninguna
            f.to.send(Msg::Frame(t, w, h, img)).unwrap();
        }
        assert!(!f.wants(6.975));
        let beep: Vec<f32> = (0..RATE / 2).map(|k| (k as f32 * 440.0 * std::f32::consts::TAU / RATE as f32).sin() * 0.5).collect();
        f.note(Note { at: 6.0, src: Source::Pcm(Arc::new(beep)), pan: -1.0, volume: 0.8, looped: false });
        let done = f.finish();
        let t = std::time::Instant::now();
        while done.lock().unwrap().is_none() && t.elapsed().as_secs() < 60 {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(done.lock().unwrap().take(), Some(Ok(path.clone())));
        let b = std::fs::read(&path).unwrap();
        // Las cajas encajan justas y en orden
        let (mut at, mut names) = (0, Vec::new());
        while at < b.len() {
            let n = u32::from_be_bytes(b[at..at + 4].try_into().unwrap()) as usize;
            names.push(String::from_utf8_lossy(&b[at + 4..at + 8]).to_string());
            assert!(n >= 8);
            at += n;
        }
        assert!(at == b.len() && names == ["ftyp", "moov", "mdat"], "{names:?}");
        println!("{} bytes en {}", b.len(), path.display());
        if std::env::var_os("DEIA_GUARDA").is_none() {
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    #[test]
    fn la_mezcla_respeta_el_momento_y_el_lado() {
        let click = Source::Pcm(Arc::new(vec![0.5; 100]));
        let note = |at: f32, pan: f32| Note { at, src: click.clone(), pan, volume: 1.0, looped: false };
        let [l, r] = mix(&[note(10.5, -1.0), note(11.0, 0.0), note(9.0, 0.0), note(99.0, 0.0)], 10.0, 2.0);
        let at = |t: f32| (t * RATE as f32) as usize + 50;
        assert!(l[at(0.5)] > 0.4 && r[at(0.5)].abs() < 0.01, "el de la izquierda");
        assert!(l[at(1.0)] > 0.4 && (l[at(1.0)] - r[at(1.0)]).abs() < 0.01, "el del centro");
        assert!(l[at(0.0)] == 0.0 && l[at(1.5)] == 0.0);
        let [l, _] = mix(&[Note { looped: true, ..note(10.0, 0.0) }], 10.0, 1.0);
        assert!(l[at(0.7)] > 0.4, "un bucle no se repite");
    }
}
