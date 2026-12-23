//! Sonidos reales: grabaciones de dominio público que prepara
//! `tools/sonidos.py` (de dónde sale cada una, en `assets/sonidos/CREDITOS.md`).

use crate::sim::{gun, GunKind as K};

macro_rules! ogg {
    ($($n:expr),+) => { [$(include_bytes!(concat!("../assets/sonidos/", $n, ".ogg")) as &[u8]),+] };
}
macro_rules! tiros {
    ($($n:literal),+ $(,)?) => {
        /// Cada familia de disparo, en tres tomas distintas.
        pub const TIROS: &[(&str, [&[u8]; 3])] = &[$(($n, ogg!(concat!("tiro_", $n, "_0"), concat!("tiro_", $n, "_1"), concat!("tiro_", $n, "_2")))),+];
    };
}
tiros!(
    "garand", "springfield", "kar98k", "enfield", "mosin", "gewehr43", "svt40", "carabina", "stg44", "bar", "bren", "dp28", "fg42", "mg42", "maxim",
    "thompson", "m3", "mp40", "sten", "ppsh", "pps", "colt", "luger", "p38", "tokarev", "revolver", "escopeta",
);

/// Familia de disparo de un arma; None para los lanzacohetes, que no hay
/// grabación libre y siguen sintetizados.
pub fn tiro(idx: u8) -> Option<usize> {
    let d = gun(idx);
    let n = match d.name.trim_end_matches(" (mira)") {
        "M1 Garand" => "garand",
        "Springfield" | "M1903 Springfield" => "springfield",
        "Kar98k" => "kar98k",
        "Lee-Enfield" => "enfield",
        "Mosin-Nagant" => "mosin",
        "Gewehr 43" => "gewehr43",
        "SVT-40" => "svt40",
        "M1 Carbine" => "carabina",
        "StG 44" => "stg44",
        "BAR" => "bar",
        "Bren" => "bren",
        "DP-28" => "dp28",
        "FG 42" => "fg42",
        "MG42" => "mg42",
        "Thompson" => "thompson",
        "M3 Grease Gun" => "m3",
        "MP40" => "mp40",
        "Sten" | "Sten Mk V" => "sten",
        "PPSh-41" => "ppsh",
        "PPS-43" => "pps",
        "Colt M1911" => "colt",
        "Luger P08" => "luger",
        "Walther P38" => "p38",
        "Tokarev TT-33" => "tokarev",
        "Webley" | "Nagant M1895" => "revolver",
        _ if d.kind == K::Mounted => "maxim",
        _ if d.kind == K::Shotgun => "escopeta",
        _ => return None,
    };
    TIROS.iter().position(|t| t.0 == n)
}

macro_rules! piezas {
    ($($v:ident $n:literal),+ $(,)?) => {
        /// Ruido de una pieza del arma o del equipo.
        #[derive(Clone, Copy, PartialEq, Debug)]
        pub enum Pieza { $($v),+ }
        /// En el mismo orden que `Pieza`.
        pub const PIEZAS: &[&[u8]] = &ogg!($($n),+);
    };
}
piezas!(
    CerrojoAbre "cerrojo_abre",
    CerrojoCierra "cerrojo_cierra",
    CargadorFuera "cargador_fuera",
    CargadorDentro "cargador_dentro",
    SubfusilFuera "subfusil_fuera",
    SubfusilDentro "subfusil_dentro",
    TamborFuera "tambor_fuera",
    TamborDentro "tambor_dentro",
    PistolaFuera "pistola_fuera",
    PistolaDentro "pistola_dentro",
    Corredera "corredera",
    MontaFusil "monta_fusil",
    MontaSubfusil "monta_subfusil",
    SueltaCerrojo "suelta_cerrojo",
    Peine "peine",
    PeineGarand "peine_garand",
    Cartucho "cartucho",
    Bala "bala",
    CorrederaEscopeta "corredera_escopeta",
    RevolverAbre "revolver_abre",
    RevolverCierra "revolver_cierra",
    SecoFusil "seco_fusil",
    SecoPistola "seco_pistola",
    Casquillo "casquillo",
    Municion "municion",
    CogeArma "coge_arma",
    CambiaArma "cambia_arma",
);

pub const LEJOS_FUSIL: [&[u8]; 2] = ogg!("lejos_fusil", "lejos_fusil2");
pub const LEJOS_SUBFUSIL: [&[u8]; 1] = ogg!("lejos_subfusil");
pub const CULATAZO: [&[u8]; 3] = ogg!("culatazo_0", "culatazo_1", "culatazo_2");
/// La bala que da en el cuerpo, el quejido del herido y el grito del que cae
pub const IMPACTO: [&[u8]; 3] = ogg!("impacto_0", "impacto_1", "impacto_2");
pub const QUEJIDO: [&[u8]; 4] = ogg!("quejido_0", "quejido_1", "quejido_2", "quejido_3");
pub const GRITO: [&[u8]; 3] = ogg!("grito_0", "grito_1", "grito_2");
pub const ANDA: [&[u8]; 6] = ogg!("anda_0", "anda_1", "anda_2", "anda_3", "anda_4", "anda_5");
pub const CORRE: [&[u8]; 6] = ogg!("corre_0", "corre_1", "corre_2", "corre_3", "corre_4", "corre_5");
pub const JADEO: [&[u8]; 3] = ogg!("jadeo_0", "jadeo_1", "jadeo_2");
pub const DEBIL: [&[u8]; 3] = ogg!("debil_0", "debil_1", "debil_2");
pub const ZOMBI_GIME: [&[u8]; 4] = ogg!("zombi_gime_0", "zombi_gime_1", "zombi_gime_2", "zombi_gime_3");
pub const ZOMBI_ATACA: [&[u8]; 4] = ogg!("zombi_ataca_0", "zombi_ataca_1", "zombi_ataca_2", "zombi_ataca_3");
pub const ZOMBI_MUERE: [&[u8]; 3] = ogg!("zombi_muere_0", "zombi_muere_1", "zombi_muere_2");

/// Muestras mono de uno de estos OGG.
pub fn muestras(ogg: &[u8]) -> Vec<f32> {
    let mut v = Vec::new();
    if let Ok(mut r) = lewton::inside_ogg::OggStreamReader::new(std::io::Cursor::new(ogg)) {
        while let Ok(Some(p)) = r.read_dec_packet_itl() {
            v.extend(p.iter().map(|&x| x as f32 / 32768.0));
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::GUNS;

    #[test]
    fn cada_arma_tiene_su_disparo() {
        for (k, d) in GUNS.iter().enumerate() {
            assert_eq!(tiro(k as u8).is_some(), !matches!(d.kind, K::Rocket | K::Melee), "{}", d.name);
        }
    }

    #[test]
    fn todas_las_grabaciones_suenan() {
        let sueltas = [&LEJOS_FUSIL[..], &LEJOS_SUBFUSIL, &CULATAZO, &IMPACTO, &QUEJIDO, &GRITO, &ANDA, &CORRE, &JADEO, &DEBIL, &ZOMBI_GIME, &ZOMBI_ATACA, &ZOMBI_MUERE, PIEZAS].concat();
        for o in TIROS.iter().flat_map(|t| t.1).chain(sueltas) {
            let v = muestras(o);
            assert!((4000..100_000).contains(&v.len()), "{} muestras", v.len());
            let m = v.iter().fold(0.0f32, |a, x| a.max(x.abs()));
            assert!((0.03..1.0).contains(&m), "pico {m}");
            assert!(v[v.len() - 40..].iter().all(|x| x.abs() < 0.05), "termina de golpe");
        }
    }

    /// Lo fuerte que se oye: el décimo de segundo de más energía, sin los graves, en dB.
    fn loud(v: &[f32], volume: f32) -> f32 {
        let (mut lp, mut y) = (0.0, Vec::new());
        for x in v {
            lp += (x - lp) * 0.02;
            y.push(x - lp);
        }
        let top = y.chunks(4410).map(|c| c.iter().map(|x| x * x).sum::<f32>() / 4410.0).fold(1e-9, f32::max);
        10.0 * (top * volume * volume).log10()
    }

    #[test]
    fn el_disparo_manda_en_la_mezcla() {
        println!("explosión {:.1}, acierto {:.1}, golpe {:.1}, ambiente {:.1}", loud(&crate::sfx::explosion(), 1.0), loud(&crate::sfx::hitmarker(), 0.8), loud(&crate::sfx::hurt(), 0.8), loud(&crate::sfx::ambience(), 0.5));
        // Con los volúmenes que usa el juego para lo de uno mismo
        let shot = TIROS.iter().flat_map(|t| t.1).map(|o| loud(&muestras(o), 0.85)).fold(0.0, f32::min);
        for (name, set, volume, below) in [("correr", &CORRE[..], 0.6, 9.0), ("quejido", &QUEJIDO, 0.9, 3.0), ("grito", &GRITO, 0.9, 3.0), ("impacto", &IMPACTO, 1.0, 1.5), ("mecanismos", PIEZAS, 0.7, 6.0)] {
            let top = set.iter().map(|o| loud(&muestras(o), volume)).fold(-99.0, f32::max);
            println!("{name}: {top:.1} dB; el disparo más flojo, {shot:.1} dB");
            assert!(top < shot - below, "{name}");
        }
    }
}
