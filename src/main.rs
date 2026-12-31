use dyno_box::{
    generate_image_from_prompt, generate_video_from_prompt, lattice_capacity, LanguageEngine,
    NumericCore, NumericField, MAX_LOGICAL_PARTICLES, NUMERIC_DIMENSIONS,
};
use std::{env, fs, process};

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.first().is_some_and(|arg| arg == "chat") {
        if let Err(error) = run_chat_command(&args[1..]) {
            eprintln!("Chat failed: {error}");
            process::exit(2);
        }
        return;
    }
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
        .expect("last logical address must be valid");
    let vector = core
        .coordinate_vector(address)
        .expect("last logical address must have a deterministic vector");
    let value = core
        .generated_value(address)
        .expect("last logical address must have a deterministic value");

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

fn run_chat_command(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let input = args
        .first()
        .ok_or("usage: dyno-box chat <message> [--fact <question> <answer>]...")?;
    let mut engine = LanguageEngine::new();
    let mut index = 1;
    while index < args.len() {
        if args[index] != "--fact" || index + 2 >= args.len() {
            return Err("facts must use --fact <question> <answer>".into());
        }
        engine.remember(&args[index + 1], &args[index + 2])?;
        index += 3;
    }
    let response = engine.respond(input)?;
    println!("{}", response.text);
    Ok(())
}

fn run_image_command(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    if args.len() < 4 {
        return Err("usage: dyno-box image <output.bmp> <width> <height> <prompt...>".into());
    }
    let output = &args[0];
    let width: u32 = args[1].parse()?;
    let height: u32 = args[2].parse()?;
    let prompt = args[3..].join(" ");
    let field = NumericField::new(0xD1_0B_0A_01);
    let report = generate_image_from_prompt(&field, &prompt, width, height)?;
    let bmp = report.encode_bmp()?;
    fs::write(output, bmp)?;
    println!("DYNO BOX image generated: {output}");
    println!("scene: {:?}; style: {:?}", report.scene, report.style);
    println!("elements: {}", report.detected_elements.join(", "));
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
    let report = generate_video_from_prompt(
        &NumericField::new(0xD1_0B_0A_01),
        &prompt,
        width,
        height,
        frames,
        fps,
    )?;
    fs::write(output, report.gif)?;
    println!("DYNO BOX video generated: {output}");
    println!(
        "size: {}x{}; frames: {}; fps: {}; duration: {} ms",
        report.width, report.height, report.frame_count, report.fps, report.duration_ms
    );
    Ok(())
}
