mod album_writer;
mod cli;
mod music_brainz;
mod read_drive;

use cd_da_reader::{CdReader, DriveInfo};
use std::io::{self, Write};

fn main() {
    let args = cli::parse_cli_args();

    let drive_label = args.disk.unwrap_or_else(|| {
        let drives = CdReader::list_drives().unwrap_or_else(|error| {
            eprintln!("Could not list CD drives: {error}");
            std::process::exit(1);
        });
        select_audio_drive(drives, io::stdout().lock()).unwrap_or_else(|error| {
            eprintln!("{error}");
            std::process::exit(1);
        })
    });
    let reader = CdReader::open_path(&drive_label).unwrap_or_else(|error| {
        eprintln!("Could not open drive {drive_label}: {error}");
        std::process::exit(1);
    });

    read_drive(
        reader,
        &drive_label,
        args.tracks.as_deref(),
        args.out_dir.as_path(),
        args.skip_artwork,
        args.number_tracks,
    );
}

fn select_audio_drive(drives: Vec<DriveInfo>, mut out: impl Write) -> io::Result<String> {
    let mut audio = drives
        .into_iter()
        .filter(|d| d.has_audio_cd)
        .map(|d| d.path)
        .peekable();
    let first = audio.next().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "No drive with a readable audio CD found",
        )
    })?;
    if audio.peek().is_some() {
        writeln!(
            out,
            "Multiple drives contain audio CDs; selecting the first ({first}). To choose a drive:"
        )?;
        for path in std::iter::once(first.clone()).chain(audio) {
            writeln!(out, "  audio-cd-ripper --disk \"{path}\"")?;
        }
    }
    Ok(first)
}

fn read_drive(
    reader: CdReader,
    drive_label: &str,
    tracks: Option<&[u8]>,
    out_dir: &std::path::Path,
    skip_artwork: bool,
    number_tracks: bool,
) {
    let result = read_drive::read_drive(
        reader,
        drive_label,
        tracks,
        out_dir,
        skip_artwork,
        number_tracks,
    );

    if let Err(error) = result {
        eprintln!("Error while reading drive {drive_label}: {error}");
        std::process::exit(1);
    }
    println!("Success!");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drive(path: &str, has_audio_cd: bool) -> DriveInfo {
        DriveInfo {
            path: path.into(),
            has_audio_cd,
        }
    }

    #[test]
    fn no_readable_audio_cd_is_an_error() {
        let mut out = Vec::new();
        let err = select_audio_drive(vec![drive("disk0", false)], &mut out).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::NotFound);
        assert!(out.is_empty());
    }

    #[test]
    fn one_audio_cd_needs_no_selection_commands() {
        let mut out = Vec::new();
        let drives = vec![drive("disk0", false), drive("disk1", true)];
        assert_eq!(select_audio_drive(drives, &mut out).unwrap(), "disk1");
        assert!(out.is_empty());
    }

    #[test]
    fn selects_first_audio_cd_and_lists_a_command_for_each_readable_disc() {
        let mut out = Vec::new();
        let drives = vec![
            drive("disk0", false),
            drive("disk1", true),
            drive("disk2", false),
            drive("disk3", true),
        ];
        assert_eq!(select_audio_drive(drives, &mut out).unwrap(), "disk1");
        let output = String::from_utf8(out).unwrap();
        let commands: Vec<_> = output
            .lines()
            .filter(|line| line.contains("--disk"))
            .collect();
        assert_eq!(
            commands,
            [
                "  audio-cd-ripper --disk \"disk1\"",
                "  audio-cd-ripper --disk \"disk3\""
            ]
        );
    }
}
