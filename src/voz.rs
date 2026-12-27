//! Hablar durante la partida: micrófono, compresión, cifrado y mezcla de lo que llega.
//!
//! La voz va del jugador al servidor y de ahí solo a quien puede oírla (`Server::hears`): lo que
//! dice el otro equipo no llega nunca a este ordenador. Por internet ya viaja dentro del túnel;
//! además se cifra aquí, para que en una red local tampoco se pueda escuchar. Quien aloja la
//! partida reparte las voces, así que su equipo sí las tiene descifradas.
//!
//! El micrófono no se abre hasta que se habla por primera vez.

use ring::{aead, agreement, hkdf, rand};
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// Muestras por segundo: voz clara sin gastar mucho.
pub const RATE: u32 = 16_000;
/// Muestras de cada paquete: 20 ms.
pub const FRAME: usize = 320;
/// Bytes de cada paquete ya comprimido.
pub const BLOCK: usize = 4 + FRAME / 2;

// ----------------------------------------------------------------------
// Compresión: ADPCM de IMA, a 4 bits por muestra. Cada paquete vale por sí solo, así que perder
// uno no estropea los siguientes.
// ----------------------------------------------------------------------

const STEPS: [i32; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66, 73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449, 494,
    544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272, 2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630, 9493, 10442, 11487,
    12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767,
];

/// Un paso del descompresor: deja en `(valor, escalón)` lo que resulta del código `c`.
fn advance((value, index): (i32, i32), c: u8) -> (i32, i32) {
    let step = STEPS[index as usize];
    let d = (step >> 3) + (0..3).filter(|b| c >> b & 1 == 1).map(|b| step >> (2 - b)).sum::<i32>();
    let v = if c & 8 == 0 { value + d } else { value - d };
    (v.clamp(-32768, 32767), (index + [-1, -1, -1, -1, 2, 4, 6, 8][(c & 7) as usize]).clamp(0, 88))
}

/// Comprime `FRAME` muestras. `index` es el escalón en el que acabó el paquete anterior.
pub fn encode(pcm: &[i16], index: &mut u8) -> Vec<u8> {
    let mut out = pcm[0].to_le_bytes().to_vec();
    out.extend([*index, 0]);
    let mut s = (pcm[0] as i32, *index as i32);
    for pair in pcm.chunks(2) {
        let mut byte = 0;
        for (k, &x) in pair.iter().enumerate() {
            let step = STEPS[s.1 as usize];
            let d = x as i32 - s.0;
            let c = ((d.abs() * 4 / step).min(7) as u8) | if d < 0 { 8 } else { 0 };
            s = advance(s, c);
            byte |= c << (4 * k);
        }
        out.push(byte);
    }
    *index = s.1 as u8;
    out
}

/// `None` si el paquete no tiene la forma que debe.
pub fn decode(b: &[u8]) -> Option<Vec<i16>> {
    if b.len() != BLOCK || b[2] > 88 {
        return None;
    }
    let mut s = (i16::from_le_bytes([b[0], b[1]]) as i32, b[2] as i32);
    Some(b[4..].iter().flat_map(|x| [x & 15, x >> 4]).map(|c| { s = advance(s, c); s.0 as i16 }).collect())
}

// ----------------------------------------------------------------------
// Cifrado: claves nuevas en cada conexión (X25519) y ChaCha20-Poly1305 en cada paquete.
// ----------------------------------------------------------------------

/// Mitad de la clave de quien se conecta: la secreta se gasta al recibir la del otro.
pub struct Offer {
    secret: Option<agreement::EphemeralPrivateKey>,
    pub public: [u8; 32],
}

/// Lo que cierra los paquetes que salen y abre los que llegan.
pub struct Lock {
    out: aead::LessSafeKey,
    inn: aead::LessSafeKey,
    sent: u64,
    /// Número del último abierto: no valen los repetidos ni los atrasados
    seen: u64,
}

struct Len32;
impl hkdf::KeyType for Len32 {
    fn len(&self) -> usize {
        32
    }
}

impl Offer {
    pub fn new() -> Option<Offer> {
        let secret = agreement::EphemeralPrivateKey::generate(&agreement::X25519, &rand::SystemRandom::new()).ok()?;
        let public = secret.compute_public_key().ok()?.as_ref().try_into().ok()?;
        Some(Offer { secret: Some(secret), public })
    }

    /// Las claves con quien ha mandado `theirs`. Solo se puede una vez.
    pub fn agree(&mut self, theirs: &[u8], server: bool) -> Option<Lock> {
        let peer = agreement::UnparsedPublicKey::new(&agreement::X25519, theirs);
        let (c, s) = if server { (theirs, &self.public[..]) } else { (&self.public[..], theirs) };
        let salt = [c, s].concat();
        agreement::agree_ephemeral(self.secret.take()?, &peer, |shared| {
            let prk = hkdf::Salt::new(hkdf::HKDF_SHA256, &salt).extract(shared);
            let key = |who: &[u8]| {
                let mut k = [0u8; 32];
                prk.expand(&[b"eginbeharraren deia voz ", who], Len32).ok()?.fill(&mut k).ok()?;
                Some(aead::LessSafeKey::new(aead::UnboundKey::new(&aead::CHACHA20_POLY1305, &k).ok()?))
            };
            let (up, down) = (key(b"sube")?, key(b"baja")?);
            let (out, inn) = if server { (down, up) } else { (up, down) };
            Some(Lock { out, inn, sent: 0, seen: 0 })
        })
        .ok()?
    }
}

fn nonce(n: u64) -> aead::Nonce {
    let mut b = [0u8; 12];
    b[4..].copy_from_slice(&n.to_le_bytes());
    aead::Nonce::assume_unique_for_key(b)
}

impl Lock {
    /// Número del paquete y, detrás, lo cifrado.
    pub fn seal(&mut self, data: &[u8]) -> Option<Vec<u8>> {
        self.sent += 1;
        let mut body = data.to_vec();
        self.out.seal_in_place_append_tag(nonce(self.sent), aead::Aad::empty(), &mut body).ok()?;
        Some([&self.sent.to_le_bytes()[..], &body].concat())
    }

    pub fn open(&mut self, data: &[u8]) -> Option<Vec<u8>> {
        let (n, body) = data.split_at_checked(8)?;
        let n = u64::from_le_bytes(n.try_into().ok()?);
        if n <= self.seen {
            return None;
        }
        let mut body = body.to_vec();
        let len = self.inn.open_in_place(nonce(n), aead::Aad::empty(), &mut body).ok()?.len();
        body.truncate(len);
        self.seen = n;
        Some(body)
    }
}

// ----------------------------------------------------------------------
// Lo que se oye: una cola por persona, mezcladas
// ----------------------------------------------------------------------

/// Lo que se guarda antes de empezar a sonar (60 ms), para que un retraso no corte la voz.
const AHEAD: usize = 3 * FRAME;
/// Más de esto (300 ms) es retraso acumulado: se salta.
const BEHIND: usize = 15 * FRAME;

#[derive(Default)]
struct Mixer {
    lines: HashMap<u8, (VecDeque<i16>, bool)>,
    volume: f32,
}

impl Mixer {
    fn push(&mut self, who: u8, pcm: &[i16]) {
        let (line, _) = self.lines.entry(who).or_default();
        line.extend(pcm);
        if line.len() > BEHIND {
            line.drain(..line.len() - AHEAD);
        }
    }

    fn fill(&mut self, out: &mut [i16]) {
        let mut sum = vec![0f32; out.len()];
        for (line, playing) in self.lines.values_mut() {
            *playing |= line.len() >= AHEAD;
            if !*playing {
                continue;
            }
            for s in &mut sum {
                match line.pop_front() {
                    Some(x) => *s += x as f32,
                    None => *playing = false,
                }
            }
        }
        for (o, s) in out.iter_mut().zip(sum) {
            // Varias voces a la vez se aplastan con suavidad en vez de recortarse
            *o = ((s * self.volume / 32768.0).tanh() * 32767.0) as i16;
        }
        // Lo que no llegó a reunir 60 ms (el final de una frase) también se dice
        self.lines.retain(|_, l| !l.0.is_empty());
        for l in self.lines.values_mut() {
            l.1 |= l.0.len() < AHEAD && l.0.len() % FRAME != 0;
        }
    }
}

// ----------------------------------------------------------------------
// Lo que se dice
// ----------------------------------------------------------------------

/// Limpia el micrófono: quita el zumbido grave, iguala el volumen y dice si hay voz.
#[derive(Default)]
struct Cleaner {
    last: (f32, f32),
    gain: f32,
    floor: f32,
    /// Paquetes que se siguen mandando al callar, para no comerse el final
    hang: u8,
}

impl Cleaner {
    fn run(&mut self, pcm: &mut [i16]) -> bool {
        if self.gain == 0.0 {
            (self.gain, self.floor) = (1.0, 120.0);
        }
        let mut e = 0.0;
        let mut buf = [0f32; FRAME];
        for (b, x) in buf.iter_mut().zip(pcm.iter()) {
            // Paso alto a unos 90 Hz
            let x = *x as f32;
            let y = x - self.last.0 + 0.965 * self.last.1;
            self.last = (x, y);
            *b = y;
            e += y * y;
        }
        let level = (e / FRAME as f32).sqrt();
        // El ruido de fondo se aprende deprisa al bajar y despacio al subir
        self.floor += (level - self.floor) * if level < self.floor { 0.2 } else { 0.004 };
        let voice = level > (self.floor * 2.8).max(150.0);
        if voice {
            self.hang = 20;
            self.gain += ((3200.0 / level).clamp(0.5, 6.0) - self.gain) * 0.06;
        }
        for (x, b) in pcm.iter_mut().zip(buf) {
            *x = ((b * self.gain / 32768.0).tanh() * 32767.0) as i16;
        }
        self.hang = self.hang.saturating_sub(!voice as u8);
        voice || self.hang > 0
    }
}

#[derive(Default)]
struct Mic {
    raw: Vec<i16>,
    clean: Cleaner,
    index: u8,
    ready: VecDeque<Vec<u8>>,
}

impl Mic {
    /// `open`: manda solo cuando se habla; si no, todo mientras se pulsa la tecla.
    fn push(&mut self, pcm: &[i16], talking: bool, open: bool) {
        self.raw.extend(pcm);
        while self.raw.len() >= FRAME {
            let mut f: Vec<i16> = self.raw.drain(..FRAME).collect();
            let voice = self.clean.run(&mut f);
            if talking && (voice || !open) {
                self.ready.push_back(encode(&f, &mut self.index));
                if self.ready.len() > 25 {
                    self.ready.pop_front();
                }
            }
        }
    }
}

/// Micrófono y auriculares en marcha. Cada uno va en su hilo y se abre cuando hace falta.
pub struct Audio {
    mic: Arc<Mutex<Mic>>,
    mixer: Arc<Mutex<Mixer>>,
    talking: Arc<AtomicBool>,
    open: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    recording: bool,
    /// Los auriculares suenan, y cuándo se intentó abrirlos por última vez
    playing: Arc<AtomicBool>,
    tried: Option<std::time::Instant>,
    /// No hay micrófono, o no deja usarlo
    pub broken: Arc<AtomicBool>,
}

impl Default for Audio {
    fn default() -> Audio {
        Audio {
            mic: Default::default(),
            mixer: Default::default(),
            talking: Default::default(),
            open: Default::default(),
            stop: Default::default(),
            recording: false,
            playing: Default::default(),
            tried: None,
            broken: Default::default(),
        }
    }
}

impl Audio {
    /// Se llama en cada cuadro: `talking` es si ahora mismo se quiere hablar.
    pub fn talk(&mut self, talking: bool, open: bool) {
        // Al volver a pulsar se prueba otra vez, por si ya han enchufado el micrófono
        let pressed = !self.talking.swap(talking, Ordering::Relaxed) && talking;
        if pressed && self.broken.load(Ordering::Relaxed) {
            self.recording = false;
        }
        self.open.store(open, Ordering::Relaxed);
        if talking && !self.recording {
            self.recording = true;
            self.broken.store(false, Ordering::Relaxed);
            let (mic, talking, open, stop, broken) = (self.mic.clone(), self.talking.clone(), self.open.clone(), self.stop.clone(), self.broken.clone());
            let run = move || {
                let push = move |pcm: &[i16]| mic.lock().unwrap().push(pcm, talking.load(Ordering::Relaxed), open.load(Ordering::Relaxed));
                if device::record(&stop, push).is_none() {
                    broken.store(true, Ordering::Relaxed);
                }
            };
            let _ = std::thread::Builder::new().name("micrófono".into()).spawn(run);
        }
    }

    /// Lo dicho desde la última vez, listo para mandar.
    pub fn said(&self) -> Vec<Vec<u8>> {
        self.mic.lock().unwrap().ready.drain(..).collect()
    }

    /// Lo que ha llegado de `who`.
    pub fn hear(&mut self, who: u8, pcm: &[i16], volume: f32) {
        {
            let mut m = self.mixer.lock().unwrap();
            m.volume = volume;
            m.push(who, pcm);
        }
        // Si se desenchufan los auriculares, se intenta de nuevo cada pocos segundos
        if !self.playing.load(Ordering::Relaxed) && self.tried.is_none_or(|t| t.elapsed().as_secs() >= 3) {
            self.tried = Some(std::time::Instant::now());
            self.playing.store(true, Ordering::Relaxed);
            let (mixer, stop, playing) = (self.mixer.clone(), self.stop.clone(), self.playing.clone());
            let _ = std::thread::Builder::new().name("voces".into()).spawn(move || {
                device::play(&stop, move |out: &mut [i16]| mixer.lock().unwrap().fill(out));
                playing.store(false, Ordering::Relaxed);
            });
        }
    }
}

impl Drop for Audio {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Aparatos de sonido en Ubuntu. ALSA convierte lo que haga falta para trabajar a 16 kHz, y en
/// los escritorios de hoy lo lleva todo a PipeWire o PulseAudio.
#[cfg(target_os = "linux")]
mod device {
    use super::*;
    use quad_alsa_sys::*;

    struct Pcm(*mut snd_pcm_t);

    impl Pcm {
        fn open(stream: snd_pcm_stream_t) -> Option<Pcm> {
            let mut p = std::ptr::null_mut();
            // SAFETY: `p` recibe el aparato abierto; si algo falla, no se usa
            unsafe {
                if snd_pcm_open(&mut p, c"default".as_ptr(), stream, 0) < 0 {
                    return None;
                }
                let pcm = Pcm(p);
                (snd_pcm_set_params(p, SND_PCM_FORMAT_S16_LE, SND_PCM_ACCESS_RW_INTERLEAVED, 1, RATE, 1, 60_000) >= 0).then_some(pcm)
            }
        }
    }

    impl Drop for Pcm {
        fn drop(&mut self) {
            // SAFETY: solo se cierra una vez, al soltarlo
            unsafe { snd_pcm_close(self.0) };
        }
    }

    pub fn record(stop: &AtomicBool, mut push: impl FnMut(&[i16]) + Send + 'static) -> Option<()> {
        let pcm = Pcm::open(SND_PCM_STREAM_CAPTURE)?;
        let mut buf = [0i16; FRAME];
        while !stop.load(Ordering::Relaxed) {
            // SAFETY: caben `FRAME` muestras de un canal en `buf`
            let n = unsafe { snd_pcm_readi(pcm.0, buf.as_mut_ptr().cast(), FRAME as _) };
            if n < 0 {
                // SAFETY: el aparato sigue abierto
                if unsafe { snd_pcm_recover(pcm.0, n as _, 1) } < 0 {
                    return None;
                }
                continue;
            }
            push(&buf[..n as usize]);
        }
        Some(())
    }

    pub fn play(stop: &AtomicBool, mut fill: impl FnMut(&mut [i16]) + Send + 'static) -> Option<()> {
        let pcm = Pcm::open(SND_PCM_STREAM_PLAYBACK)?;
        let mut buf = [0i16; FRAME];
        while !stop.load(Ordering::Relaxed) {
            fill(&mut buf);
            // SAFETY: `buf` tiene `FRAME` muestras de un canal
            let n = unsafe { snd_pcm_writei(pcm.0, buf.as_ptr().cast(), FRAME as _) };
            // SAFETY: el aparato sigue abierto
            if n < 0 && unsafe { snd_pcm_recover(pcm.0, n as _, 1) } < 0 {
                return None;
            }
        }
        Some(())
    }
}

/// Aparatos de sonido en Windows, con `winmm`: el sistema convierte a 16 kHz.
#[cfg(windows)]
mod device {
    use super::*;

    #[repr(C, packed)]
    struct Format {
        tag: u16,
        channels: u16,
        rate: u32,
        bytes_per_sec: u32,
        align: u16,
        bits: u16,
        extra: u16,
    }

    #[repr(C)]
    struct Header {
        data: *mut i16,
        len: u32,
        recorded: u32,
        user: usize,
        flags: u32,
        loops: u32,
        next: *mut Header,
        reserved: usize,
    }

    const DONE: u32 = 1;
    const DEFAULT_DEVICE: u32 = u32::MAX;
    const FORMAT: Format = Format { tag: 1, channels: 1, rate: RATE, bytes_per_sec: RATE * 2, align: 2, bits: 16, extra: 0 };
    const SIZE: u32 = std::mem::size_of::<Header>() as u32;
    /// Trozos en danza, de 20 ms
    const PARTS: usize = 5;

    #[link(name = "winmm")]
    extern "system" {
        fn waveInOpen(h: *mut usize, dev: u32, f: *const Format, cb: usize, inst: usize, flags: u32) -> u32;
        fn waveInPrepareHeader(h: usize, b: *mut Header, size: u32) -> u32;
        fn waveInAddBuffer(h: usize, b: *mut Header, size: u32) -> u32;
        fn waveInStart(h: usize) -> u32;
        fn waveInReset(h: usize) -> u32;
        fn waveInUnprepareHeader(h: usize, b: *mut Header, size: u32) -> u32;
        fn waveInClose(h: usize) -> u32;
        fn waveOutOpen(h: *mut usize, dev: u32, f: *const Format, cb: usize, inst: usize, flags: u32) -> u32;
        fn waveOutPrepareHeader(h: usize, b: *mut Header, size: u32) -> u32;
        fn waveOutWrite(h: usize, b: *mut Header, size: u32) -> u32;
        fn waveOutReset(h: usize) -> u32;
        fn waveOutUnprepareHeader(h: usize, b: *mut Header, size: u32) -> u32;
        fn waveOutClose(h: usize) -> u32;
    }

    /// Las muestras y sus cabeceras. No se mueven de sitio mientras el sistema las usa.
    struct Parts {
        pcm: Box<[[i16; FRAME]; PARTS]>,
        heads: Box<[Header; PARTS]>,
    }

    impl Parts {
        fn new() -> Parts {
            let mut pcm = Box::new([[0i16; FRAME]; PARTS]);
            let heads = std::array::from_fn(|k| Header { data: pcm[k].as_mut_ptr(), len: FRAME as u32 * 2, recorded: 0, user: 0, flags: 0, loops: 0, next: std::ptr::null_mut(), reserved: 0 });
            Parts { pcm, heads: Box::new(heads) }
        }

        fn done(&self, k: usize) -> bool {
            // SAFETY: el sistema cambia `flags` desde otro hilo
            unsafe { std::ptr::read_volatile(&self.heads[k].flags) & DONE != 0 }
        }
    }

    fn pause() {
        std::thread::sleep(std::time::Duration::from_millis(4));
    }

    pub fn record(stop: &AtomicBool, mut push: impl FnMut(&[i16]) + Send + 'static) -> Option<()> {
        let mut h = 0usize;
        // SAFETY: `h` recibe el aparato; si no se abre, no se usa
        if unsafe { waveInOpen(&mut h, DEFAULT_DEVICE, &FORMAT, 0, 0, 0) } != 0 {
            return None;
        }
        let mut parts = Parts::new();
        let mut ok = true;
        // SAFETY: las cabeceras viven hasta después de `waveInReset`, que las devuelve todas
        unsafe {
            for b in parts.heads.iter_mut() {
                ok &= waveInPrepareHeader(h, b, SIZE) == 0 && waveInAddBuffer(h, b, SIZE) == 0;
            }
            ok &= waveInStart(h) == 0;
        }
        let mut k = 0;
        while ok && !stop.load(Ordering::Relaxed) {
            if !parts.done(k) {
                pause();
                continue;
            }
            push(&parts.pcm[k][..(parts.heads[k].recorded as usize / 2).min(FRAME)]);
            // SAFETY: el sistema ya ha terminado con este trozo
            ok = unsafe { waveInAddBuffer(h, &mut parts.heads[k], SIZE) } == 0;
            k = (k + 1) % PARTS;
        }
        // SAFETY: se recuperan todos los trozos antes de soltarlos
        unsafe {
            waveInReset(h);
            for b in parts.heads.iter_mut() {
                waveInUnprepareHeader(h, b, SIZE);
            }
            waveInClose(h);
        }
        ok.then_some(())
    }

    pub fn play(stop: &AtomicBool, mut fill: impl FnMut(&mut [i16]) + Send + 'static) -> Option<()> {
        let mut h = 0usize;
        // SAFETY: `h` recibe el aparato; si no se abre, no se usa
        if unsafe { waveOutOpen(&mut h, DEFAULT_DEVICE, &FORMAT, 0, 0, 0) } != 0 {
            return None;
        }
        let mut parts = Parts::new();
        let mut ok = true;
        // SAFETY: las cabeceras viven hasta después de `waveOutReset`, que las devuelve todas
        unsafe {
            for b in parts.heads.iter_mut() {
                ok &= waveOutPrepareHeader(h, b, SIZE) == 0 && waveOutWrite(h, b, SIZE) == 0;
            }
        }
        let mut k = 0;
        while ok && !stop.load(Ordering::Relaxed) {
            if !parts.done(k) {
                pause();
                continue;
            }
            fill(&mut parts.pcm[k]);
            // SAFETY: el sistema ya ha terminado con este trozo
            ok = unsafe { waveOutWrite(h, &mut parts.heads[k], SIZE) } == 0;
            k = (k + 1) % PARTS;
        }
        // SAFETY: se recuperan todos los trozos antes de soltarlos
        unsafe {
            waveOutReset(h);
            for b in parts.heads.iter_mut() {
                waveOutUnprepareHeader(h, b, SIZE);
            }
            waveOutClose(h);
        }
        ok.then_some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Algo parecido a una voz: un tono con armónicos que sube y baja.
    fn speech(n: usize) -> Vec<i16> {
        (0..n)
            .map(|k| {
                let t = k as f32 / RATE as f32;
                let f = |h: f32| (t * 170.0 * h * std::f32::consts::TAU).sin() / h;
                ((f(1.0) + f(2.0) + f(3.0) + f(5.0)) * 5000.0 * (0.6 + 0.4 * (t * 25.0).sin())) as i16
            })
            .collect()
    }

    #[test]
    fn se_comprime_sin_estropearla() {
        let pcm = speech(FRAME * 50);
        let mut index = 0;
        let (mut noise, mut signal) = (0f64, 0f64);
        for (k, f) in pcm.chunks(FRAME).enumerate() {
            let b = encode(f, &mut index);
            assert_eq!(b.len(), BLOCK);
            for (a, b) in f.iter().zip(decode(&b).unwrap()).filter(|_| k > 0) {
                noise += (*a as f64 - b as f64).powi(2);
                signal += (*a as f64).powi(2);
            }
        }
        let db = 10.0 * (signal / noise).log10();
        assert!(db > 20.0, "{db:.1} dB");
        // Lo que venga mal de la red se descarta
        assert!(decode(&[]).is_none() && decode(&[0; BLOCK + 1]).is_none() && decode(&[255; BLOCK]).is_none());
    }

    #[test]
    fn solo_la_abre_quien_tiene_la_clave() {
        let (mut a, mut b, mut spy) = (Offer::new().unwrap(), Offer::new().unwrap(), Offer::new().unwrap());
        let (pa, pb) = (a.public, b.public);
        let (mut client, mut server) = (a.agree(&pb, false).unwrap(), b.agree(&pa, true).unwrap());
        let block = encode(&speech(FRAME), &mut 0);
        let sealed = client.seal(&block).unwrap();
        assert!(!sealed.windows(16).any(|w| w == &block[20..36]), "la voz viaja a la vista");
        assert!(spy.agree(&pa, true).unwrap().open(&sealed).is_none(), "la abre otro");
        let mut touched = sealed.clone();
        touched[40] ^= 1;
        assert!(server.open(&touched).is_none(), "se acepta manipulada");
        assert_eq!(server.open(&sealed).as_deref(), Some(&block[..]));
        assert!(server.open(&sealed).is_none(), "se acepta repetida");
        let back = server.seal(b"hola").unwrap();
        assert_eq!(client.open(&back).as_deref(), Some(&b"hola"[..]));
        assert!(server.open(&back).is_none(), "vale en la dirección contraria");
        assert!(client.open(&[1, 2, 3]).is_none());
        // Una clave pública que anula el secreto no vale
        assert!(Offer::new().unwrap().agree(&[0; 32], true).is_none());
    }

    #[test]
    fn las_voces_se_mezclan_y_no_se_atrasan() {
        let mut m = Mixer { volume: 1.0, ..Default::default() };
        let mut out = [0i16; FRAME];
        m.push(1, &[8000; FRAME]);
        m.fill(&mut out);
        assert_eq!(out[0], 0, "suena sin esperar a tener margen");
        m.push(1, &[8000; FRAME * 2]);
        m.push(2, &[8000; FRAME * 3]);
        m.fill(&mut out);
        assert!(out[0] > 12000, "no se oyen las dos: {}", out[0]);
        // Diez segundos de golpe no se quedan en cola
        for _ in 0..500 {
            m.push(3, &[1; FRAME]);
        }
        assert!(m.lines[&3].0.len() <= BEHIND);
        for _ in 0..40 {
            m.fill(&mut out);
        }
        assert!(m.lines.is_empty() && out == [0; FRAME], "no se callan");
    }

    #[test]
    fn el_micro_abierto_calla_con_el_ruido_de_fondo() {
        let mut mic = Mic::default();
        let mut r = crate::math::Rng::new(3);
        let mut noise = |n: usize, a: f32| (0..n).map(|_| r.range(-a, a) as i16).collect::<Vec<_>>();
        mic.push(&noise(FRAME * 100, 150.0), true, true);
        assert!(mic.ready.len() < 5, "manda ruido: {}", mic.ready.len());
        mic.push(&speech(FRAME * 10), true, true);
        assert!(mic.ready.len() >= 9, "no se entera de que se habla");
        // Sin pulsar la tecla no sale nada
        mic.ready.clear();
        mic.push(&speech(FRAME * 10), false, false);
        assert!(mic.ready.is_empty());
    }
}
