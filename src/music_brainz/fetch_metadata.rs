use super::calculate_id;
use cd_da_reader::Toc;
use serde::Deserialize;
use std::time::Duration;

#[derive(Debug, Deserialize)]
pub struct MusicBrainzResponse {
    pub releases: Option<Vec<Release>>,
}

#[derive(Debug, Deserialize)]
pub struct Release {
    pub id: String,
    pub title: String,
    pub date: Option<String>,
    pub country: Option<String>,
    pub barcode: Option<String>,
    pub disambiguation: Option<String>,
    pub genres: Option<Vec<Genre>>,
    pub tags: Option<Vec<Genre>>,
    #[serde(rename = "cover-art-archive")]
    pub cover_art_archive: Option<CoverArtArchive>,
    pub media: Option<Vec<Medium>>,
    #[serde(rename = "artist-credit")]
    pub artist_credit: Option<Vec<ArtistCredit>>,
}

#[derive(Debug, Deserialize)]
pub struct Genre {
    pub name: String,
}

#[derive(Debug, Deserialize)]
pub struct CoverArtArchive {
    pub front: bool,
}

#[derive(Debug, Deserialize)]
pub struct Medium {
    pub position: u32,
    pub format: Option<String>, // "CD", etc.
    #[serde(default)]
    pub discs: Vec<Disc>,
    pub tracks: Option<Vec<Track>>,
}

#[derive(Debug, Deserialize)]
pub struct Disc {
    pub id: String,
}

#[derive(Debug, Deserialize)]
pub struct Track {
    pub number: Option<String>, // "1", "2", …
    pub title: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ArtistCredit {
    pub name: String,
}

#[derive(Debug)]
pub enum MusicBrainzError {
    #[allow(dead_code)]
    Network(ureq::Error),
    #[allow(dead_code)]
    Parse(serde_json::Error),
    NotFound,
    RateLimited,
}

impl From<ureq::Error> for MusicBrainzError {
    fn from(error: ureq::Error) -> Self {
        match &error {
            ureq::Error::StatusCode(404) => MusicBrainzError::NotFound,
            ureq::Error::StatusCode(429) => MusicBrainzError::RateLimited,
            _ => MusicBrainzError::Network(error),
        }
    }
}

impl From<serde_json::Error> for MusicBrainzError {
    fn from(error: serde_json::Error) -> Self {
        MusicBrainzError::Parse(error)
    }
}

pub struct MusicBrainzClient {
    agent: ureq::Agent,
    user_agent: String,
}

impl MusicBrainzClient {
    pub fn new(app_name: &str, app_version: &str, contact: &str) -> Self {
        let user_agent = format!("{app_name}/{app_version} ({contact})");
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(15)))
            .build()
            .into();

        Self { agent, user_agent }
    }

    fn lookup_by_disc_id(
        &self,
        id: &str,
        toc_query: &str,
        includes: &[&str],
    ) -> Result<MusicBrainzResponse, MusicBrainzError> {
        let mut url: String = format!("https://musicbrainz.org/ws/2/discid/{}", id);
        let mut query_params = Vec::new();

        if !includes.is_empty() {
            query_params.push(format!("inc={}", includes.join("+")));
        }

        if !toc_query.is_empty() {
            query_params.push(format!("toc={toc_query}"));
            query_params.push("cdstubs=no".to_string());
            query_params.push("media-format=all".to_string());
        }

        if !query_params.is_empty() {
            url.push('?');
            url.push_str(&query_params.join("&"));
        }

        let response = self
            .agent
            .get(&url)
            .header("User-Agent", &self.user_agent)
            .header("Accept", "application/json")
            .call()?
            .body_mut()
            .read_json()?;

        Ok(response)
    }

    pub fn lookup_releases(&self, toc: &Toc) -> Result<ReleaseMatches, MusicBrainzError> {
        let disc = calculate_id::calculate_music_brainz_disc(toc);

        println!(
            "MusicBrainz Disc ID: {id} (https://musicbrainz.org/cdtoc/{id})",
            id = disc.id
        );

        let includes: Vec<&str> = vec!["recordings", "artist-credits", "genres"];

        let response = self.lookup_by_disc_id(&disc.id, &disc.toc_query, &includes)?;
        Ok(Self::release_matches(&response, &disc.id))
    }

    pub(crate) fn release_matches(response: &MusicBrainzResponse, disc_id: &str) -> ReleaseMatches {
        let mut exact = Vec::new();
        let mut possible = Vec::new();
        for release in response.releases.iter().flatten() {
            let media = release.media.as_deref().unwrap_or_default();
            if let Some(medium) = media
                .iter()
                .find(|m| m.discs.iter().any(|d| d.id == disc_id))
            {
                exact.push((release, medium));
            } else if let Some(medium) = media
                .iter()
                .find(|m| m.format.as_deref().is_some_and(is_cd_media_format))
            {
                // A TOC-based lookup can return releases without an exact Disc ID.
                // Keep the existing first-CD fallback within each such release.
                possible.push((release, medium));
            }
        }
        let exact_match = !exact.is_empty();
        let candidates = if exact_match { exact } else { possible };
        ReleaseMatches {
            exact_match,
            albums: candidates
                .into_iter()
                .filter_map(|(release, medium)| Self::parse_album(release, medium))
                .collect(),
        }
    }

    fn parse_album(release: &Release, medium: &Medium) -> Option<Album> {
        let title = release.title.clone();
        let country = release.country.clone().unwrap_or("unknown".to_string());
        let date = release.date.clone().unwrap_or("Unknown date".to_string());

        let disc = AlbumDisc::new(medium.position, medium.tracks.as_deref()?);
        let media = release.media.as_deref()?;
        let other_discs = media
            .iter()
            .filter(|m| m.position != disc.number && m.is_cd())
            .map(|m| AlbumDisc::new(m.position, m.tracks.as_deref().unwrap_or_default()))
            .collect();

        let album = Album {
            release_id: release.id.clone(),
            barcode: release.barcode.clone(),
            disambiguation: release.disambiguation.clone(),
            title,
            country,
            disc,
            medium_count: media.len(),
            other_discs,
            artist: Self::parse_artist(&release.artist_credit),
            date,
            genres: Self::parse_genres(release),
            front_cover_url: Self::parse_cover_art(release),
        };

        Some(album)
    }

    fn parse_artist(artist_credit: &Option<Vec<ArtistCredit>>) -> String {
        let Some(artist_credit) = artist_credit else {
            return "Unknown artist".to_string();
        };

        if artist_credit.is_empty() {
            return "Unknown artist".to_string();
        }

        // TODO: add other credited artists
        let Some(artist) = artist_credit.first() else {
            return "Unknown artist".to_string();
        };

        artist.name.clone()
    }

    fn parse_cover_art(release: &Release) -> Option<String> {
        let Some(cover_art) = &release.cover_art_archive else {
            return None;
        };

        if cover_art.front {
            return Some(format!(
                "https://coverartarchive.org/release/{}/front",
                release.id
            ));
        }

        None
    }

    fn parse_genres(release: &Release) -> Vec<String> {
        let genre_source = release.genres.as_ref().or(release.tags.as_ref());
        let Some(genre_source) = genre_source else {
            return Vec::new();
        };

        let mut genres: Vec<String> = genre_source
            .iter()
            .map(|genre| genre.name.clone())
            .filter(|name| !name.trim().is_empty())
            .collect();
        genres.sort();
        genres.dedup();
        genres
    }
}

fn is_cd_media_format(format: &str) -> bool {
    format.contains("CD")
}

#[derive(Debug)]
pub struct ReleaseMatches {
    pub exact_match: bool,
    pub albums: Vec<Album>,
}

#[derive(Debug)]
pub struct Album {
    pub release_id: String,
    pub barcode: Option<String>,
    pub disambiguation: Option<String>,
    pub disc: AlbumDisc,
    // The medium's position is relative to the entire release (including non-CD media).
    pub medium_count: usize,
    pub other_discs: Vec<AlbumDisc>,
    pub title: String,
    pub country: String,
    pub date: String,
    pub artist: String,
    pub genres: Vec<String>,
    pub front_cover_url: Option<String>,
}

impl Album {
    pub fn discs(&self) -> impl Iterator<Item = &AlbumDisc> {
        std::iter::once(&self.disc).chain(&self.other_discs)
    }

    pub fn next_disc_number(&self) -> Option<u32> {
        self.other_discs
            .iter()
            .map(|disc| disc.number)
            .filter(|&n| n > self.disc.number)
            .min()
    }
}

impl Medium {
    fn is_cd(&self) -> bool {
        !self.discs.is_empty() || self.format.as_deref().is_some_and(is_cd_media_format)
    }
}

#[derive(Debug)]
pub struct AlbumDisc {
    pub number: u32,
    pub tracks: Vec<AlbumTrack>,
}

impl AlbumDisc {
    fn new(number: u32, tracks: &[Track]) -> Self {
        Self {
            number,
            tracks: tracks.iter().filter_map(AlbumTrack::new).collect(),
        }
    }
}

#[derive(Debug)]
pub struct AlbumTrack {
    pub num: u32,
    pub title: String,
}

impl AlbumTrack {
    fn new(track: &Track) -> Option<Self> {
        let Some(track_num) = &track.number else {
            return None;
        };

        let Ok(parsed_track_num) = track_num.parse::<u32>() else {
            return None;
        };

        let title = track.title.clone().unwrap_or("unknown track".to_string());

        Some(Self {
            num: parsed_track_num,
            title,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn lookup(disc_id: &str) -> Album {
        let response = serde_json::from_value(json!({ "releases": [
            { "id": "a", "title": "First edition", "media": [
                { "position": 1, "format": "DVD" },
                { "position": 2, "format": "CD",
                  "tracks": [{ "number": "1", "title": "First CD" }] }
            ] },
            { "id": "b", "title": "Second edition", "media": [
                { "position": 1, "format": "CD", "discs": [{ "id": "disc-one" }],
                  "tracks": [{ "number": "1", "title": "In the Flesh?" }] },
                { "position": 2, "format": "CD", "discs": [{ "id": "other-pressing" }, { "id": "disc-two" }],
                  "tracks": [{ "number": "1", "title": "Hey You" }] }
            ] }
        ] })).unwrap();
        MusicBrainzClient::release_matches(&response, disc_id)
            .albums
            .into_iter()
            .next()
            .unwrap()
    }

    #[test]
    fn uses_the_matching_medium_and_its_release() {
        let album = lookup("disc-two");
        assert_eq!(album.title, "Second edition");
        assert_eq!(album.disc.number, 2);
        assert_eq!(album.disc.tracks[0].num, 1);
        assert_eq!(album.disc.tracks[0].title, "Hey You");
        assert_eq!(album.other_discs[0].tracks[0].title, "In the Flesh?");
        assert_eq!(album.medium_count, 2);
        assert_eq!(album.next_disc_number(), None);
        assert_eq!(lookup("disc-one").next_disc_number(), Some(2));
    }

    #[test]
    fn falls_back_to_the_first_cd_when_no_disc_id_matches() {
        let album = lookup("unknown");
        assert_eq!(album.title, "First edition");
        assert_eq!(album.disc.number, 2);
        assert_eq!(album.disc.tracks[0].title, "First CD");
        assert!(album.other_discs.is_empty());
        assert_eq!(album.medium_count, 2); // DVD + CD; the selected CD is disc 2/2.
    }
}
