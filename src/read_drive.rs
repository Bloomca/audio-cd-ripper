use crate::album_writer::write_album;
use crate::cli::CliArgs;
use crate::music_brainz::{Album, MusicBrainzClient};
use crate::release_choice::choose_release;
use std::io::{Error, Result};

use cd_da_reader::CdReader;

pub fn read_drive(reader: CdReader, drive_label: &str, args: &CliArgs) -> Result<()> {
    println!("Using audio CD drive: {drive_label}");

    let toc = reader
        .read_toc()
        .map_err(|error| Error::other(error.to_string()))?;

    let client = MusicBrainzClient::new(
        "audio-cd-ripper",
        env!("CARGO_PKG_VERSION"),
        env!("CARGO_PKG_REPOSITORY"),
    );

    let matches = client
        .lookup_releases(&toc)
        .map_err(|error| Error::other(format!("MusicBrainz lookup failed: {error:?}")))?;
    let Some(album) = choose_release(&matches, &args.release, args.disk.as_deref())? else {
        return Ok(()); // Cancelled the picker; do not start a rip.
    };

    print_album_info(album);

    if let Some(selected_tracks) = &args.tracks {
        println!("Only ripping selected tracks: {selected_tracks:?}");
    }

    if args.skip_artwork {
        println!("Skipping artwork as requested");
    }

    write_album(
        album,
        &reader,
        &toc,
        args.tracks.as_deref(),
        &args.out_dir,
        args.skip_artwork,
        args.number_tracks,
    )?;
    println!("Success!");
    Ok(())
}

fn print_album_info(album: &Album) {
    if album.medium_count > 1 {
        println!(
            "MusicBrainz indicates a multi-disc release: this is disc {}/{}.",
            album.disc.number, album.medium_count
        );
    }
    println!("Tracks on this disc: {}", album.disc.tracks.len());
}
