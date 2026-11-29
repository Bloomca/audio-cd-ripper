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

    pub fn lookup_metadata(&self, toc: &Toc) -> Option<Album> {
        let disc = calculate_id::calculate_music_brainz_disc(toc);

        println!("MusicBrainzId: {}", disc.id);

        let includes: Vec<&str> = vec!["recordings", "artist-credits", "genres"];

        let result = self.lookup_by_disc_id(&disc.id, &disc.toc_query, &includes);

        match result {
            Ok(response) => self.parse_metadata(&response, &disc.id),
            Err(error) => {
                println!("{:#?}", error);

                None
            }
        }
    }

    fn parse_metadata(&self, response: &MusicBrainzResponse, disc_id: &str) -> Option<Album> {
        let (release, medium) = Self::select_medium(response.releases.as_deref()?, disc_id)?;

        let title = release.title.clone();
        let country = release.country.clone().unwrap_or("unknown".to_string());
        let date = release.date.clone().unwrap_or("Unknown date".to_string());

        let album_tracks = self.parse_album_tracks(medium.tracks.as_ref()?);

        let album = Album {
            title,
            country,
            disc_number: medium.position,
            tracks: album_tracks,
            artist: self.parse_artist(&release.artist_credit),
            date,
            genres: self.parse_genres(release),
            front_cover_url: self.parse_cover_art(release),
        };

        Some(album)
    }

    fn select_medium<'a>(
        releases: &'a [Release],
        disc_id: &str,
    ) -> Option<(&'a Release, &'a Medium)> {
        let mut first_cd = None;
        for release in releases {
            for medium in release.media.as_deref().unwrap_or_default() {
                if medium.discs.iter().any(|disc| disc.id == disc_id) {
                    return Some((release, medium));
                }
                if first_cd.is_none() && medium.format.as_deref().is_some_and(is_cd_media_format) {
                    first_cd = Some((release, medium));
                }
            }
        }
        // A TOC-based lookup can return releases without an exact Disc ID match.
        first_cd
    }

    fn parse_album_tracks(&self, tracks: &Vec<Track>) -> Vec<AlbumTrack> {
        let mut result: Vec<AlbumTrack> = Vec::new();

        for track in tracks {
            if let Some(album_track) = AlbumTrack::new(track) {
                result.push(album_track);
            }
        }

        result
    }

    fn parse_artist(&self, artist_credit: &Option<Vec<ArtistCredit>>) -> String {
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

    fn parse_cover_art(&self, release: &Release) -> Option<String> {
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

    fn parse_genres(&self, release: &Release) -> Vec<String> {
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
pub struct Album {
    pub disc_number: u32,
    pub title: String,
    pub country: String,
    pub date: String,
    pub artist: String,
    pub genres: Vec<String>,
    pub tracks: Vec<AlbumTrack>,
    pub front_cover_url: Option<String>,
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
        MusicBrainzClient::new("test", "0", "test")
            .parse_metadata(&response, disc_id)
            .unwrap()
    }

    #[test]
    fn uses_the_matching_medium_and_its_release() {
        let album = lookup("disc-two");
        assert_eq!(album.title, "Second edition");
        assert_eq!(album.disc_number, 2);
        assert_eq!(album.tracks[0].num, 1);
        assert_eq!(album.tracks[0].title, "Hey You");
    }

    #[test]
    fn falls_back_to_the_first_cd_when_no_disc_id_matches() {
        let album = lookup("unknown");
        assert_eq!(album.title, "First edition");
        assert_eq!(album.disc_number, 2);
        assert_eq!(album.tracks[0].title, "First CD");
    }
}
