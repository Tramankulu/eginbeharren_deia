use std::time::{Duration, Instant};
fn sliced(until: Instant) {
    loop {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() { return; }
        if left < Duration::from_micros(150) { std::thread::yield_now(); } else { std::thread::sleep(left / 8); }
    }
}
fn measure(name: &str, f: impl Fn(Instant)) {
    let (mut worst, mut sum) = (Duration::ZERO, Duration::ZERO);
    for _ in 0..200 { let a = Instant::now(); f(a + Duration::from_micros(16_667)); worst = worst.max(a.elapsed()); sum += a.elapsed(); }
    println!("MEDIDA {name}: media {:?}, peor {worst:?}", sum / 200);
}
#[test]
fn medir() {
    let plain = |t: Instant| std::thread::sleep(t - Instant::now());
    measure("normal", plain);
    measure("trozos", sliced);
    #[cfg(target_os = "macos")]
    {
        extern "C" { fn pthread_set_qos_class_self_np(c: u32, r: i32) -> i32; }
        std::thread::spawn(move || {
            println!("MEDIDA qos {}", unsafe { pthread_set_qos_class_self_np(0x21, 0) });
            measure("qos normal", plain);
            measure("qos trozos", sliced);
        }).join().unwrap();
    }
}
