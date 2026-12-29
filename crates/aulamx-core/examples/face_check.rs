// SPDX-License-Identifier: GPL-3.0-or-later
use std::env;

use aulamx_core::face::{cosine, FaceEngine};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        eprintln!("uso: cargo run -p aulamx-core --example face_check -- <imagen> [imagen...]");
        return Ok(());
    }
    let mut engine = FaceEngine::load()?;
    let mut embs: Vec<(String, Vec<f32>)> = Vec::new();
    for path in &args[1..] {
        let img = image::open(path)?.to_rgb8();
        let t = std::time::Instant::now();
        let faces = engine.detect(&img)?;
        println!("{path}: {} rostro(s) en {:?}", faces.len(), t.elapsed());
        for (i, f) in faces.iter().enumerate().take(3) {
            println!("  #{} score={:.3} bbox=({:.1},{:.1},{:.1},{:.1})", i, f.score, f.x, f.y, f.w, f.h);
        }
        if let Some(f) = faces.first() {
            let e = engine.embed(&img, &f.landmarks)?;
            embs.push((path.clone(), e));
        }
    }
    for i in 0..embs.len() {
        for j in (i + 1)..embs.len() {
            println!("cos({}, {}) = {:.4}", embs[i].0, embs[j].0, cosine(&embs[i].1, &embs[j].1));
        }
    }
    Ok(())
}
