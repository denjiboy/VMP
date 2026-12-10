use std::time::Duration;

use vmp::audio::AudioEngine;
use vmp::audio::eq::EqSettings;
use vmp::types::MediaKind;

fn main() {
    env_logger::init();
    let path = std::env::args().nth(1).expect("path");
    let mut engine = AudioEngine::new(0.4, EqSettings::default());
    engine.load(path.into(), MediaKind::Audio, 0.0, 3.0);
    for i in 0..25 {
        std::thread::sleep(Duration::from_millis(150));
        println!(
            "{i:02} pos={:.3} playing={} finished={} viz={} err={:?}",
            engine.position(),
            engine.is_playing(),
            engine.is_finished(),
            engine.visualizer().len(),
            engine.take_error()
        );
    }
}
