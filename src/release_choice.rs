#[cfg(test)]
mod tests;

use std::io::{self, IsTerminal, Write};

use dialoguer::{Select, console::Style, theme::ColorfulTheme};

use crate::music_brainz::{Album, ReleaseMatches};

pub enum ReleaseMode {
    Auto,
    Pick,
    ById(String),
}

pub fn choose_release<'a>(
    matches: &'a ReleaseMatches,
    mode: &ReleaseMode,
    explicit_disk: Option<&str>,
) -> io::Result<Option<&'a Album>> {
    select(
        matches,
        mode,
        explicit_disk,
        io::stdout().lock(),
        pick_interactively,
    )
}

fn select<'a>(
    matches: &'a ReleaseMatches,
    mode: &ReleaseMode,
    explicit_disk: Option<&str>,
    mut out: impl Write,
    pick: impl FnOnce(&[String]) -> io::Result<Option<usize>>,
) -> io::Result<Option<&'a Album>> {
    let albums = &matches.albums;
    let Some(first) = albums.first() else {
        return Err(io::Error::other(
            "MusicBrainz returned no usable CD releases for this disc",
        ));
    };
    writeln!(out)?;
    if !matches.exact_match {
        writeln!(
            out,
            "No exact Disc ID match. These are possible TOC matches; using the first CD on the chosen release."
        )?;
    } else if albums.len() > 1 {
        writeln!(out, "{} releases match this Disc ID exactly.", albums.len())?;
    }

    let album = match mode {
        ReleaseMode::Auto => first,
        ReleaseMode::Pick => {
            let choices: Vec<_> = albums.iter().map(|a| format!("{} [{}]", edition(a), a.release_id)).collect();
            let Some(index) = pick(&choices)? else {
                writeln!(out, "Cancelled. No tracks were ripped.\n")?;
                return Ok(None);
            };
            &albums[index]
        }
        ReleaseMode::ById(id) => {
            albums.iter().find(|a| a.release_id.eq_ignore_ascii_case(id)).ok_or_else(|| {
                io::Error::other(format!("Release {id} is not a candidate for this disc. Use --list-releases to choose an available edition."))
            })?
        }
    };
    let show_alternatives = matches!(mode, ReleaseMode::Auto) && albums.len() > 1;
    let label = if show_alternatives {
        "Using the first candidate"
    } else {
        "Using release"
    };
    let base = if std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty()) {
        Style::new().force_styling(false)
    } else {
        Style::new()
    };
    writeln!(
        out,
        "{label}: {}",
        base.clone().blue().bold().apply_to(edition(album))
    )?;
    if show_alternatives {
        let muted = base.dim();
        writeln!(out, "{}", muted.apply_to("Other available releases:"))?;
        for other in &albums[1..] {
            writeln!(out, "  {}", muted.apply_to(edition(other)))?;
        }
        let disk_arg = explicit_disk
            .map(|d| format!(" --disk \"{d}\""))
            .unwrap_or_default();
        writeln!(
            out,
            "To choose interactively, run: audio-cd-ripper{disk_arg} --list-releases"
        )?;
    }
    writeln!(out)?;
    Ok(Some(album))
}

fn edition(album: &Album) -> String {
    let barcode = album
        .barcode
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or("unknown");
    let mut label = format!(
        "{} — {} | {} | {} | barcode {}",
        album.artist, album.title, album.country, album.date, barcode
    );
    if let Some(note) = album.disambiguation.as_deref().filter(|s| !s.is_empty()) {
        label.push_str(" | ");
        label.push_str(note);
    }
    // Keep externally supplied labels on one terminal row (no embedded control sequences).
    label.retain(|c| !c.is_control());
    label
}

fn pick_interactively(choices: &[String]) -> io::Result<Option<usize>> {
    if !io::stdin().is_terminal() || !io::stderr().is_terminal() {
        return Err(io::Error::other(
            "--list-releases needs an interactive terminal. Omit it to use the default, or pass --release <MBID> for a specific edition.",
        ));
    }
    Select::with_theme(&ColorfulTheme::default())
        .with_prompt("Choose a release (↑/↓ to move, Enter to select, Esc to cancel)")
        .items(choices)
        .default(0)
        .interact_opt()
        .map_err(io::Error::other)
}
