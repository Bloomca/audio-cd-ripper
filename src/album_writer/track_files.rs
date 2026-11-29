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
    fn numbered(self, filename: &str) -> String {
        if self.disc == 1 {
            format!("{:02} - {filename}", self.track)
        } else {
            format!("{}-{:02} - {filename}", self.disc, self.track)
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

#[derive(Default)]
pub(super) struct FilenamePlan {
    ambiguous: HashSet<String>,
    numbered_owners: HashMap<String, TrackId>,
}

impl FilenamePlan {
    pub fn new<'a>(tracks: impl Iterator<Item = (TrackId, &'a str)>) -> Self {
        let mut groups = HashMap::<String, Vec<(TrackId, String)>>::new();
        for (id, title) in tracks {
            let plain = plain_filename(title);
            groups
                .entry(plain.to_lowercase())
                .or_default()
                .push((id, id.numbered(&plain)));
        }
        let mut plan = Self::default();
        let mut pending: Vec<_> = groups
            .iter()
            .filter(|(_, tracks)| tracks.len() > 1)
            .map(|(name, _)| name.clone())
            .collect();
        while let Some(name) = pending.pop() {
            if !plan.ambiguous.insert(name.clone()) {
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
        let filename = plain_filename(title);
        let plain = dir.join(&filename);
        let key = filename.to_lowercase();
        let mut use_numbers = self.ambiguous.contains(&key);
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
                    let dest = dir.join(found.numbered(&filename));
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
        let numbered = dir.join(id.numbered(&filename));
        match inspect(&numbered)? {
            Existing::Track(found) if found == id => already_saved(&numbered),
            Existing::Missing if use_numbers => Ok(Some(numbered)),
            _ if use_numbers => Err(conflict(&numbered)),
            _ => Ok(Some(plain)),
        }
    }
}

fn already_saved(path: &Path) -> io::Result<Option<PathBuf>> {
    println!("Track already saved: {}", path.display());
    Ok(None)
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
