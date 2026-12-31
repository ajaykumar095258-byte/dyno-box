use dyno_box::{
    lattice_capacity, render_native_image, render_native_video, NumericCore, MAX_LOGICAL_PARTICLES,
    NUMERIC_DIMENSIONS,
};
use std::{env, fs, process};

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.first().is_some_and(|arg| arg == "video") {
        if let Err(error) = run_video_command(&args[1..]) {
            eprintln!("Video generation failed: {error}");
            process::exit(2);
        }
        return;
    }
    if args.first().is_some_and(|arg| arg == "image") {
        if let Err(error) = run_image_command(&args[1..]) {
            eprintln!("Image generation failed: {error}");
            process::exit(2);
        }
        return;
    }
    let core = NumericCore::new(0xD1_0B_0A_01);
    let address = MAX_LOGICAL_PARTICLES - 1;
    let coordinate = core
        .address_to_coordinate(address)
        .expect("last address is valid");
    let vector = core
        .coordinate_vector(address)
        .expect("last address vector is valid");
    let value = core
        .generated_value(address)
        .expect("last address value is valid");
    println!("DYNO BOX — Phase 01 Numeric Core");
    println!("logical addresses: {MAX_LOGICAL_PARTICLES}");
    println!("cubic lattice side: 46,416");
    println!("physical lattice address capacity: {}", lattice_capacity());
    println!("last address: {address}");
    println!(
        "last address coordinate: ({}, {}, {})",
        coordinate.x, coordinate.y, coordinate.z
    );
    println!("generated value: {value:?}");
    println!("deterministic dimensions: {NUMERIC_DIMENSIONS}");
    println!("first 4 coordinates: {:?}", &vector[..4]);
}

fn run_image_command(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    if args.len() < 4 {
        return Err("usage: dyno-box image <output.bmp> <width> <height> <prompt...>".into());
    }
    let output = &args[0];
    let width: u32 = args[1].parse()?;
    let height: u32 = args[2].parse()?;
    let prompt = args[3..].join(" ");
    let report = render_native_image(&prompt, width, height, 0xD1_0B_0A_01)?;
    fs::write(output, report.encode_bmp()?)?;
    println!("DYNO BOX image generated: {output}");
    println!(
        "renderer: {}; field samples: {}",
        report.renderer, report.field_samples
    );
    println!("size: {}x{}", report.image.width, report.image.height);
    Ok(())
}

fn run_video_command(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    if args.len() < 6 {
        return Err(
            "usage: dyno-box video <output.gif> <width> <height> <frames> <fps> <prompt...>".into(),
        );
    }
    let output = &args[0];
    let width: u32 = args[1].parse()?;
    let height: u32 = args[2].parse()?;
    let frames: usize = args[3].parse()?;
    let fps: u8 = args[4].parse()?;
    let prompt = args[5..].join(" ");
    let report = render_native_video(&prompt, width, height, frames, fps, 0xD1_0B_0A_01)?;
    fs::write(output, report.gif)?;
    println!("DYNO BOX native video generated: {output}");
    println!("renderer: {}", report.renderer);
    println!(
        "size: {}x{}; frames: {}; fps: {}; duration: {} ms",
        report.width, report.height, report.frame_count, report.fps, report.duration_ms
    );
    Ok(())
}
