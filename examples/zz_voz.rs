use deia::voz::*;
fn main() {
    let mut a = Audio::default();
    let (mut n, mut got, mut pcm_all) = (0u32, 0, vec![]);
    let t = std::time::Instant::now();
    while t.elapsed().as_secs_f32() < 6.0 {
        a.talk(true, false);
        for b in a.said() { got += 1; pcm_all.extend(decode(&b).unwrap()); }
        while n < (t.elapsed().as_secs_f32() * 50.0) as u32 + 4 {
            let f: Vec<i16> = (0..FRAME).map(|k| (((n as usize * FRAME + k) as f32 * 700.0 * 6.28318 / RATE as f32).sin() * 9000.0) as i16).collect();
            a.hear(1, &f, 1.0);
            n += 1;
        }
        std::thread::sleep(std::time::Duration::from_millis(16));
    }
    let z = pcm_all.windows(2).filter(|w| w[0] < 0 && w[1] >= 0).count() as f32 / (pcm_all.len() as f32 / RATE as f32);
    println!("paquetes grabados {got} (300 = 6 s), tono grabado {z:.0} Hz, pico {}, roto {:?}", pcm_all.iter().map(|x| x.unsigned_abs()).max().unwrap_or(0), a.broken);
}
