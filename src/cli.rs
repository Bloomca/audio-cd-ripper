use std::env;
use std::path::PathBuf;

pub struct CliArgs {
    pub disk: Option<String>,
    pub tracks: Option<Vec<u8>>,
    pub out_dir: PathBuf,
    pub skip_artwork: bool,
    pub number_tracks: bool,
}

pub fn parse_cli_args() -> CliArgs {
    let mut disk: Option<String> = None;
    let mut tracks: Option<Vec<u8>> = None;
    let mut out: Option<String> = None;
    let mut skip_artwork = false;
    let mut number_tracks = false;
    let mut args = env::args().skip(1);

    while let Some(arg) = args.next() {
        if matches!(arg.as_str(), "help" | "--help" | "-h" | "---help") {
            print_help();
            std::process::exit(0);
        }

        if let Some(value) = arg.strip_prefix("--disk=") {
            disk = Some(value.to_string());
            continue;
        }

        if arg == "--disk" {
            let Some(value) = args.next() else {
                exit_with_usage_error("Expected a value after --disk");
            };

            disk = Some(value);
            continue;
        }

        if let Some(value) = arg.strip_prefix("--track=") {
            tracks = Some(parse_tracks(value));
            continue;
        }

        if arg == "--track" {
            let Some(value) = args.next() else {
                exit_with_usage_error("Expected a value after --track");
            };

            tracks = Some(parse_tracks(&value));
            continue;
        }

        if let Some(value) = arg.strip_prefix("--out=") {
            out = Some(value.to_string());
            continue;
        }

        if arg == "--out" {
            let Some(value) = args.next() else {
                exit_with_usage_error("Expected a value after --out");
            };

            out = Some(value);
            continue;
        }

        if arg == "--number-tracks" {
            number_tracks = true;
            continue;
        }

        if arg == "--skip-artwork" {
            skip_artwork = true;
            continue;
        }

        exit_with_usage_error(&format!("Unknown argument: {arg}"));
    }

    let out_dir = resolve_out_dir(out.as_deref());

    CliArgs {
        disk,
        tracks,
        out_dir,
        skip_artwork,
        number_tracks,
    }
}

fn parse_tracks(value: &str) -> Vec<u8> {
    let mut tracks = Vec::new();

    for part in value.split(',') {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }

        let Ok(track) = trimmed.parse::<u8>() else {
            exit_with_usage_error(&format!("Invalid track number in --track: {trimmed}"));
        };

        if track > 99 {
            exit_with_usage_error(&format!(
                "Track number out of range in --track: {track} (expected 0..=99)"
            ));
        }

        tracks.push(track);
    }

    if tracks.is_empty() {
        exit_with_usage_error("--track was provided but no valid track numbers were found");
    }

    tracks.sort();
    tracks.dedup();
    tracks
}

fn resolve_out_dir(out: Option<&str>) -> PathBuf {
    let path = match out {
        Some(raw_path) => PathBuf::from(raw_path),
        None => match env::current_dir() {
            Ok(current_dir) => current_dir,
            Err(error) => {
                println!("Failed to resolve current directory: {error}");
                std::process::exit(1);
            }
        },
    };

    if !path.exists() {
        exit_with_usage_error(&format!(
            "Output directory does not exist: {}",
            path.display()
        ));
    }

    if !path.is_dir() {
        exit_with_usage_error(&format!(
            "Output path is not a directory: {}",
            path.display()
        ));
    }

    path
}

fn print_help() {
    print!(
        r#"Audio CD ripper

Usage:
  audio-cd-ripper [OPTIONS]
  audio-cd-ripper help

With no options, this application finds a drive with an audio CD, looks up the
disc metadata on MusicBrainz, and saves all tracks as FLAC files with embedded
info in an album folder under the current directory. It also downloads cover art
when available, so the album is recognized by any modern music player with
relevant information like artist, album name, release year and so on.

Tracks normally use their titles as filenames. Titles that would collide get
numbered across the release. Multi-disc albums should automatically resolve to
the same directory.

Options:
  --disk <PATH>        CD drive path (e.g. disk4, \\.\E:, /dev/sr0,
                       depending on the platform)
  --track <LIST>       Comma-separated track numbers to rip (0..=99), e.g. 1,2,5
  --out <DIR>          Existing output directory (defaults to current directory)
  --skip-artwork       Skip downloading album artwork
  --number-tracks      Prefix every filename with the track number
                       (disc and track on multi-CD releases)
  --help, -h           Show this help message and exit

Examples:
  audio-cd-ripper
  audio-cd-ripper --track 1,2,5 --number-tracks
  audio-cd-ripper --out ./Music --skip-artwork
"#
    );
}

fn exit_with_usage_error(message: &str) -> ! {
    println!("{message}");
    println!("Run 'audio-cd-ripper help' to see available options.");
    std::process::exit(2);
}
