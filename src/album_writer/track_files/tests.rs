use super::*;
use flac_codec::{
    byteorder::LittleEndian,
    encode::{FlacByteWriter, Options},
    metadata::update,
};
use std::io::{BufWriter, Write};

fn id(disc: u32, track: u32) -> TrackId {
    TrackId { disc, track }
}

fn tagged(path: &Path, disc: Option<u32>, track: u32) {
    let mut encoder = FlacByteWriter::<BufWriter<fs::File>, LittleEndian>::create(
        path,
        Options::default(),
        44100,
        16,
        1,
        Some(2),
    )
    .unwrap();
    encoder.write_all(&[0; 2]).unwrap();
    encoder.finalize().unwrap();
    update(path, |blocks| {
        blocks.update::<VorbisComment>(|tags| {
            if let Some(disc) = disc {
                tags.set("DISCNUMBER", disc);
            }
            tags.set("TRACKNUMBER", track);
        });
        Ok::<(), flac_codec::Error>(())
    })
    .unwrap();
}

#[test]
fn always_numbers_unique_tracks_and_reuses_plain_rips() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let tracks = [(id(1, 5), "Intro")];
    let plan = FilenamePlan::new(Numbering::Always { multi_disc: false }, tracks.into_iter());
    let numbered = dir.join("05 - Intro.flac");
    assert_eq!(
        plan.resolve(dir, id(1, 5), "Intro").unwrap(),
        Some(numbered.clone())
    );
    let plain = dir.join("Intro.flac");
    tagged(&plain, Some(1), 5);
    let original = fs::read(&plain).unwrap();
    assert!(plan.resolve(dir, id(1, 5), "Intro").unwrap().is_none());
    assert!(!plain.exists());
    assert_eq!(fs::read(&numbered).unwrap(), original);
}

#[test]
fn always_includes_the_disc_for_every_cd_in_a_set() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let tracks = [(id(1, 5), "Intro"), (id(2, 5), "Finale")];
    let plan = FilenamePlan::new(Numbering::Always { multi_disc: true }, tracks.into_iter());
    assert_eq!(
        plan.resolve(dir, id(1, 5), "Intro").unwrap(),
        Some(dir.join("1-05 - Intro.flac"))
    );
    assert_eq!(
        plan.resolve(dir, id(2, 5), "Finale").unwrap(),
        Some(dir.join("2-05 - Finale.flac"))
    );
}

#[test]
fn switching_modes_reuses_a_numbered_first_disc_track() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let tracks = [(id(1, 1), "Intro"), (id(2, 1), "Intro")];
    let plan = FilenamePlan::new(Numbering::Always { multi_disc: true }, tracks.into_iter());
    let old = dir.join("01 - Intro.flac");
    tagged(&old, Some(1), 1);
    assert!(plan.resolve(dir, id(1, 1), "Intro").unwrap().is_none());
    assert!(!old.exists());
    assert!(dir.join("1-01 - Intro.flac").exists());
    let default_plan = FilenamePlan::new(Numbering::OnCollision, tracks.into_iter());
    assert!(
        default_plan
            .resolve(dir, id(1, 1), "Intro")
            .unwrap()
            .is_none()
    );
    assert!(dir.join("1-01 - Intro.flac").exists());
}

#[test]
fn numbers_all_three_collisions_even_when_ripped_in_reverse_order() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let tracks = [
        (id(1, 1), "Intro?"),
        (id(1, 7), "Intro"),
        (id(2, 3), "Intro"),
        (id(2, 4), "Outro"),
    ];
    let names = [
        "01 - Intro.flac",
        "07 - Intro.flac",
        "2-03 - Intro.flac",
        "Outro.flac",
    ];
    let plan = FilenamePlan::new(Numbering::OnCollision, tracks.into_iter());
    for ((id, title), name) in tracks.into_iter().zip(names).rev() {
        let path = plan.resolve(dir, id, title).unwrap().unwrap();
        assert_eq!(path, dir.join(name));
        tagged(&path, Some(id.disc), id.track);
    }
    for (id, title) in tracks {
        assert!(plan.resolve(dir, id, title).unwrap().is_none());
    }
}

#[test]
fn migrates_an_old_plain_file_without_reripping_it() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let original = dir.join("Intro.flac");
    tagged(&original, Some(2), 3);
    let bytes = fs::read(&original).unwrap();
    let plan = FilenamePlan::new(
        Numbering::OnCollision,
        [(id(1, 1), "Intro"), (id(2, 3), "Intro")].into_iter(),
    );
    assert_eq!(
        plan.resolve(dir, id(1, 1), "Intro").unwrap(),
        Some(dir.join("01 - Intro.flac"))
    );
    assert!(!original.exists());
    assert_eq!(fs::read(dir.join("2-03 - Intro.flac")).unwrap(), bytes);
    assert!(plan.resolve(dir, id(2, 3), "Intro").unwrap().is_none());
}

#[test]
fn checks_tags_even_for_an_unexpected_collision() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let plan = FilenamePlan::new(Numbering::OnCollision, [(id(1, 2), "Intro")].into_iter());
    tagged(&dir.join("Intro.flac"), Some(1), 8);
    let new_path = plan.resolve(dir, id(1, 2), "Intro").unwrap().unwrap();
    assert_eq!(new_path, dir.join("02 - Intro.flac"));
    assert!(dir.join("08 - Intro.flac").is_file());
    tagged(&new_path, Some(1), 2);
    assert!(plan.resolve(dir, id(1, 2), "Intro").unwrap().is_none());
}

#[test]
fn preserves_unidentified_files_and_refuses_occupied_numbered_paths() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let plain = dir.join("Intro.flac");
    tagged(&plain, None, 1);
    let plan = FilenamePlan::new(Numbering::OnCollision, [(id(1, 1), "Intro")].into_iter());
    let numbered = dir.join("01 - Intro.flac");
    let original = fs::read(&plain).unwrap();
    assert_eq!(
        plan.resolve(dir, id(1, 1), "Intro").unwrap(),
        Some(numbered.clone())
    );
    fs::write(&numbered, b"not a FLAC").unwrap();
    assert_eq!(
        plan.resolve(dir, id(1, 1), "Intro").unwrap_err().kind(),
        ErrorKind::AlreadyExists
    );
    assert_eq!(fs::read(&plain).unwrap(), original);
    assert_eq!(fs::read(&numbered).unwrap(), b"not a FLAC");
    assert!(move_noclobber(&plain, &numbered).is_err());
    assert_eq!(fs::read(&plain).unwrap(), original);
}

#[test]
fn literal_numbered_title_does_not_move_another_tracks_numbered_file() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let plan = FilenamePlan::new(
        Numbering::OnCollision,
        [
            (id(1, 1), "Intro"),
            (id(1, 2), "Intro"),
            (id(1, 3), "01 - Intro"),
        ]
        .into_iter(),
    );
    tagged(&dir.join("01 - Intro.flac"), Some(1), 1);
    assert_eq!(
        plan.resolve(dir, id(1, 3), "01 - Intro").unwrap(),
        Some(dir.join("03 - 01 - Intro.flac"))
    );
    assert!(plan.resolve(dir, id(1, 1), "Intro").unwrap().is_none());
}
