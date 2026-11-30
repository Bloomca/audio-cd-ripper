use super::*;
use crate::music_brainz::MusicBrainzClient;
use serde_json::json;

fn matches(id: &str) -> ReleaseMatches {
    let response = serde_json::from_value(json!({"releases": [
        {"id":"other", "title":"Possible", "media":[{"position":1,"format":"CD","tracks":[]}]},
        {"id":"eu", "title":"European edition", "country":"XE", "media":[
            {"position":1,"format":"CD","discs":[{"id":"match"}],"tracks":[]}]},
        {"id":"jp", "title":"Japanese edition", "country":"JP", "date":"2015", "barcode":"12345", "disambiguation":"reissue", "media":[
            {"position":1,"format":"CD","tracks":[]},
            {"position":2,"format":"CD","discs":[{"id":"match"}],"tracks":[{"number":"1","title":"Disc two"}]}]}
    ]})).unwrap();
    MusicBrainzClient::release_matches(&response, id)
}

fn no_prompt(_: &[String]) -> io::Result<Option<usize>> {
    panic!("unexpected terminal prompt")
}

#[test]
fn auto_uses_first_exact_match_and_discloses_ambiguity() {
    let candidates = matches("match");
    let mut out = Vec::new();
    let album = select(
        &candidates,
        &ReleaseMode::Auto,
        Some("disk4"),
        &mut out,
        no_prompt,
    )
    .unwrap()
    .unwrap();
    assert_eq!(album.release_id, "eu");
    let output = String::from_utf8(out).unwrap();
    assert!(output.contains("2 releases match this Disc ID exactly"));
    assert!(output.contains("Using the first candidate"));
    let (_, alternatives) = output.split_once("Other available releases:").unwrap();
    assert!(alternatives.contains("Japanese edition"));
    assert!(!output.contains("https://musicbrainz.org/release/"));
    assert_eq!(output.matches("European edition").count(), 1);
    assert!(output.starts_with('\n') && output.ends_with("\n\n"));
    assert!(!alternatives.contains("European edition"));
    assert!(!alternatives.contains("Possible"));
    assert!(alternatives.contains("--disk \"disk4\" --list-releases"));
}

#[test]
fn picker_can_choose_a_different_release_and_its_matching_disc() {
    let candidates = matches("match");
    let album = select(&candidates, &ReleaseMode::Pick, None, io::sink(), |items| {
        assert_eq!(items.len(), 2);
        assert!(items[1].contains("JP | 2015 | barcode 12345 | reissue"));
        Ok(Some(1))
    })
    .unwrap()
    .unwrap();
    assert_eq!(album.release_id, "jp");
    assert_eq!(album.disc.number, 2);
    assert_eq!(album.disc.tracks[0].title, "Disc two");
}

#[test]
fn cancelling_the_picker_does_not_return_an_album_to_rip() {
    let candidates = matches("match");
    assert!(
        select(&candidates, &ReleaseMode::Pick, None, io::sink(), |_| Ok(
            None
        ))
        .unwrap()
        .is_none()
    );
}

#[test]
fn explicit_id_must_be_a_candidate_and_never_prompts() {
    let candidates = matches("match");
    let by_id = |s: &str| {
        select(
            &candidates,
            &ReleaseMode::ById(s.into()),
            None,
            io::sink(),
            no_prompt,
        )
    };
    assert_eq!(by_id("JP").unwrap().unwrap().release_id, "jp");
    assert!(by_id("other").is_err());
}

#[test]
fn fuzzy_results_are_labeled_and_keep_the_previous_default() {
    let candidates = matches("no match");
    let mut out = Vec::new();
    let album = select(&candidates, &ReleaseMode::Auto, None, &mut out, no_prompt)
        .unwrap()
        .unwrap();
    assert_eq!(album.release_id, "other");
    let output = String::from_utf8(out).unwrap();
    assert!(output.contains("No exact Disc ID match"));
    assert!(output.contains("audio-cd-ripper --list-releases"));
    assert!(!output.contains("--disk"));
}
