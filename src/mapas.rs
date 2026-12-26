//! Mapas propios (hechos en Blender) que el anfitrión manda a quien no los tiene.
//!
//! El cliente pide trozos numerados y vuelve a pedir los que no llegan. Lo que se
//! recibe viene de un desconocido: se guarda en una carpeta aparte, se comprueba
//! y, al abrirlo, no puede leer ningún otro archivo del equipo (`model::folder`).

use crate::net::{c2s, R, W};
use crate::world::World;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub const MAX_SIZE: usize = 64 << 20;
pub const CHUNK: usize = 1100;
/// Trozos que se piden en cada paquete
pub const PER_REQUEST: usize = 24;
/// Trozos que manda el servidor en cada tick (0,8 MB/s), para no ahogar la
/// partida de quienes ya están jugando.
pub const PER_TICK: usize = 12;
const RETRY: Duration = Duration::from_millis(600);
/// Trozos en vuelo: medio segundo largo a la velocidad del servidor
const IN_FLIGHT: usize = 288;

pub const FOLDER: &str = "mapas-recibidos";

/// Comprime un mapa para mandarlo.
pub fn squeeze(bytes: &[u8]) -> std::io::Result<Vec<u8>> {
    let mut z = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
    z.write_all(bytes)?;
    z.finish()
}

/// Lo descomprime sin pasar de `MAX_SIZE`: unos pocos bytes no pueden llenar la memoria.
fn stretch(bytes: &[u8]) -> std::io::Result<Vec<u8>> {
    let mut out = Vec::new();
    flate2::read::DeflateDecoder::new(bytes).take(MAX_SIZE as u64).read_to_end(&mut out)?;
    Ok(out)
}

fn file(id: u32) -> Option<PathBuf> {
    // shortcut: no se borran los antiguos, poner un tope si la carpeta llega a molestar
    crate::config::config_dir().map(|d| d.join(FOLDER).join(format!("{id:08x}.glb")))
}

/// Lo que dice el servidor de su mapa.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Info {
    pub id: u32,
    pub scale: f32,
    /// Bytes que se mandan (comprimido)
    pub size: u32,
    /// Prueba de que quien pide es quien dice ser su dirección
    pub cookie: u32,
}

impl Info {
    pub fn write(&self, w: &mut W) {
        w.u32(self.id);
        w.f32(self.scale);
        w.u32(self.size);
        w.u32(self.cookie);
    }

    pub fn read(r: &mut R) -> Option<Info> {
        let i = Info { id: r.u32()?, scale: r.f32()?, size: r.u32()?, cookie: r.u32()? };
        (i.size > 0 && i.size as usize <= MAX_SIZE && (0.001..=1000.0).contains(&i.scale)).then_some(i)
    }

    fn matches(&self, bytes: &[u8]) -> bool {
        crate::model::fingerprint(bytes) ^ self.scale.to_bits() == self.id
    }

    /// El archivo, si ya se tiene: el del catálogo o uno recibido otro día.
    pub fn find(&self) -> Option<PathBuf> {
        let own = crate::model::own_maps().into_iter().map(|m| m.file);
        own.into_iter().chain(file(self.id)).find(|p| std::fs::read(p).is_ok_and(|b| self.matches(&b)))
    }

    /// Abre el mapa. Un archivo roto puede hacer saltar el lector: no se lleva el juego por delante.
    pub fn load(&self, path: &std::path::Path) -> Result<World, String> {
        open(path, self.scale)
    }
}

/// Abre un mapa de Blender sin que un archivo roto cierre el juego.
pub fn open(path: &std::path::Path, scale: f32) -> Result<World, String> {
    std::panic::catch_unwind(|| World::from_scene(path, scale)).unwrap_or_else(|_| Err("archivo dañado".into()))
}

/// Descarga en marcha.
pub struct Download {
    pub info: Info,
    data: Vec<u8>,
    have: Vec<bool>,
    asked: Vec<Option<Instant>>,
    pub got: usize,
    /// Antes de aquí está todo
    first: usize,
}

impl Download {
    pub fn new(info: Info) -> Download {
        let size = info.size as usize;
        let n = size.div_ceil(CHUNK);
        Download { info, data: vec![0; size], have: vec![false; n], asked: vec![None; n], got: 0, first: 0 }
    }

    /// De 0 a 1.
    pub fn progress(&self) -> f32 {
        self.got as f32 / self.have.len() as f32
    }

    /// Paquetes con lo que toca pedir ahora.
    pub fn requests(&mut self) -> Vec<W> {
        while self.have.get(self.first) == Some(&true) {
            self.first += 1;
        }
        let now = Instant::now();
        let end = (self.first + IN_FLIGHT).min(self.have.len());
        let due: Vec<usize> = (self.first..end).filter(|&k| !self.have[k] && self.asked[k].is_none_or(|t| now - t > RETRY)).collect();
        due.chunks(PER_REQUEST)
            .map(|c| {
                let mut w = W::new(c2s::MAP_GET);
                w.u32(self.info.cookie);
                w.u8(c.len() as u8);
                for &k in c {
                    self.asked[k] = Some(now);
                    w.u32(k as u32);
                }
                w
            })
            .collect()
    }

    /// Apunta un trozo; `true` si era nuevo.
    pub fn receive(&mut self, r: &mut R) -> Option<bool> {
        let (id, k) = (r.u32()?, r.u32()? as usize);
        if id != self.info.id || *self.have.get(k)? {
            return Some(false);
        }
        let to = k * CHUNK..((k + 1) * CHUNK).min(self.data.len());
        let bytes = r.take(to.len())?;
        self.data[to].copy_from_slice(bytes);
        self.have[k] = true;
        self.got += 1;
        Some(true)
    }

    pub fn complete(&self) -> bool {
        self.got == self.have.len()
    }

    /// Comprueba lo recibido y lo guarda para otras veces.
    pub fn save(&self) -> Result<PathBuf, String> {
        let data = stretch(&self.data).map_err(|e| e.to_string())?;
        if !self.info.matches(&data) {
            return Err("no coincide con el del servidor".into());
        }
        let path = file(self.info.id).ok_or("no hay carpeta de usuario")?;
        let e = |e: std::io::Error| e.to_string();
        std::fs::create_dir_all(path.parent().unwrap_or(&path)).map_err(e)?;
        std::fs::write(&path, &data).map_err(e)?;
        Ok(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_mapa_se_comprime_y_no_puede_estallar() {
        let map: Vec<u8> = (0..200_000u32).flat_map(|k| (k / 7).to_le_bytes()).collect();
        let small = squeeze(&map).unwrap();
        assert!(small.len() * 3 < map.len());
        assert_eq!(stretch(&small).unwrap(), map);
        let bomb = squeeze(&vec![0; MAX_SIZE + 5_000_000]).unwrap();
        assert_eq!(stretch(&bomb).unwrap().len(), MAX_SIZE);
        assert!(stretch(&[7; 40]).is_err());
    }
}
