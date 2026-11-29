#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use flac_codec::metadata::{VorbisComment, block};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TrackId {
    pub disc: u32,
    pub track: u32,
}

impl TrackId {
    fn numbered(self, filename: &str, include_disc: bool) -> String {
        if include_disc {
            format!("{}-{:02} - {filename}", self.disc, self.track)
        } else {
            format!("{:02} - {filename}", self.track)
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Numbering {
    OnCollision,
    Always { multi_disc: bool },
}

impl Numbering {
    fn include_disc(self, id: TrackId) -> bool {
        match self {
            Self::OnCollision => id.disc != 1,
            Self::Always { multi_disc } => multi_disc,
        }
    }
}

pub(super) fn sanitize_title(title: &str) -> String {
    const FORBIDDEN: &[char] = &['\\', '/', ':', '*', '?', '"', '<', '>', '|'];
    let name: String = title.chars().filter(|c| !FORBIDDEN.contains(c)).collect();
    match name.as_str() {
        "" | "." | ".." => "Untitled".into(),
        _ => name,
    }
}

fn plain_filename(title: &str) -> String {
    // Keep the same basename as previous versions so we can recognize existing rips.
    Path::new(&sanitize_title(title))
        .with_extension("flac")
        .to_string_lossy()
        .into_owned()
}

pub(super) struct FilenamePlan {
    numbering: Numbering,
    numbered_titles: HashSet<String>,
    numbered_owners: HashMap<String, TrackId>,
}

impl FilenamePlan {
    pub fn new<'a>(numbering: Numbering, tracks: impl Iterator<Item = (TrackId, &'a str)>) -> Self {
        let mut groups = HashMap::<String, Vec<(TrackId, String)>>::new();
        for (id, title) in tracks {
            let plain = plain_filename(title);
            groups
                .entry(plain.to_lowercase())
                .or_default()
                .push((id, id.numbered(&plain, numbering.include_disc(id))));
        }
        let mut plan = Self {
            numbering,
            numbered_titles: HashSet::new(),
            numbered_owners: HashMap::new(),
        };
        let mut pending: Vec<_> = groups
            .iter()
            .filter(|(_, tracks)| numbering != Numbering::OnCollision || tracks.len() > 1)
            .map(|(name, _)| name.clone())
            .collect();
        while let Some(name) = pending.pop() {
            if !plan.numbered_titles.insert(name.clone()) {
                continue;
            }
            for (id, numbered) in &groups[&name] {
                let key = numbered.to_lowercase();
                // A literal title like "01 - Intro" must not take another track's numbered path.
                if groups.contains_key(&key) {
                    pending.push(key.clone());
                }
                plan.numbered_owners.insert(key, *id);
            }
        }
        plan
    }

    /// Returns None only when the requested track is already saved with matching tags.
    pub fn resolve(&self, dir: &Path, id: TrackId, title: &str) -> io::Result<Option<PathBuf>> {
        let already_saved = |path: &Path| {
            println!(
                "Skipping track #{}: {title} (found the same track in {}; disc and track tags match).",
                id.track,
                path.display()
            );
            Ok(None)
        };
        let filename = plain_filename(title);
        let plain = dir.join(&filename);
        let key = filename.to_lowercase();
        let mut use_numbers = self.numbered_titles.contains(&key);
        match inspect(&plain)? {
            Existing::Missing => (),
            Existing::Unknown => {
                println!(
                    "Leaving {} untouched (could not identify disc and track)",
                    plain.display()
                );
                use_numbers = true;
            }
            Existing::Track(found) if found == id && !use_numbers => return already_saved(&plain),
            Existing::Track(found) => {
                use_numbers = true;
                // If the plain path is itself a planned numbered name, its owner belongs there.
                if self.numbered_owners.get(&key) != Some(&found) {
                    let dest =
                        dir.join(found.numbered(&filename, self.numbering.include_disc(found)));
                    match inspect(&dest)? {
                        Existing::Missing => {
                            move_noclobber(&plain, &dest)?;
                            println!("Renamed {} to {}", plain.display(), dest.display());
                        }
                        Existing::Track(at_dest) if at_dest == found => (),
                        _ => return Err(conflict(&dest)),
                    }
                }
            }
        }

        // A previous rip may already have used the numbered path because the plain one was occupied.
        let include_disc = self.numbering.include_disc(id);
        let numbered = dir.join(id.numbered(&filename, include_disc));
        match inspect(&numbered)? {
            Existing::Track(found) if found == id => return already_saved(&numbered),
            Existing::Missing => (),
            _ if use_numbers => return Err(conflict(&numbered)),
            _ => (),
        }

        // Switching modes can change the prefix (e.g. 01 vs 1-01). Reuse a tagged
        // rip rather than encoding it again. Only the explicit flag requests a rename.
        let alternate = dir.join(id.numbered(&filename, !include_disc));
        if matches!(inspect(&alternate)?, Existing::Track(found) if found == id) {
            if self.numbering == Numbering::OnCollision {
                return already_saved(&alternate);
            }
            move_noclobber(&alternate, &numbered)?;
            println!("Renamed {} to {}", alternate.display(), numbered.display());
            return already_saved(&numbered);
        }
        Ok(Some(if use_numbers { numbered } else { plain }))
    }
}

fn conflict(path: &Path) -> io::Error {
    io::Error::new(
        ErrorKind::AlreadyExists,
        format!(
            "Refusing to overwrite {}: existing file does not identify the expected track",
            path.display()
        ),
    )
}

enum Existing {
    Missing,
    Unknown,
    Track(TrackId),
}

fn inspect(path: &Path) -> io::Result<Existing> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Existing::Missing),
        Err(e) => return Err(e),
        Ok(meta) if !meta.is_file() => return Ok(Existing::Unknown),
        _ => (),
    }
    let Ok(Some(tags)) = block::<_, VorbisComment>(path) else {
        return Ok(Existing::Unknown);
    };
    let number = |tag| tags.get(tag)?.parse::<u32>().ok().filter(|&n| n > 0);
    Ok(match (number("DISCNUMBER"), number("TRACKNUMBER")) {
        (Some(disc), Some(track)) => Existing::Track(TrackId { disc, track }),
        _ => Existing::Unknown,
    })
}

// Unlike std::fs::rename, this never replaces an existing destination. In particular,
// never let TempPath delete the *original rip* if it fails to move it.
pub(super) fn move_noclobber(from: &Path, to: &Path) -> io::Result<()> {
    let mut path = tempfile::TempPath::try_from_path(from)?;
    path.disable_cleanup(true);
    path.persist_noclobber(to).map_err(|e| e.error)
}
