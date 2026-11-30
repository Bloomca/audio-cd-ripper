## Audio CD ripper

This is a small CLI application to rip audio CDs into local files. Currently, it only supports [FLAC](https://xiph.org/flac/) (and probably will stay this way).

It uses [rust-cd-da-reader](https://github.com/Bloomca/rust-cd-da-reader) library underneath, so it works on every major platform (Windows, macOS and Linux). It uses [MusicBrainz](https://musicbrainz.org/) for metadata tags and cover art, if possible.

By default, it will try to automatically detect a CD drive with an audio CD in it and will create a folder for the album from where you run it, but you can specify both a specific disk (with a `--disk` argument) and the output folder (with a `--out` argument).

Tracks normally use just the title as their filename. However, if there are multiple tracks with the same name, they get the track number in front of them (e.g. `05 – Untitled.flac` and `11 – Untitled.flac`). If there are multiple discs, they also get a disc number in front of the track number to avoid collision.

To number **every** filename, run `audio-cd-ripper --number-tracks`. A single-CD release uses only track numbers like `05 - Title.flac`; and a multi-CD release uses `1-05 - Title.flac` on disc 1 and `2-05 - Title.flac` on disc 2, even if you rip only one disc or use `--track`.

When resuming, the ripper checks the FLAC's `DISCNUMBER` and `TRACKNUMBER` metadata. A previously saved track with matching tags is skipped or renamed if there are multiple tracks with the same title. Tracks without metadata (in theory this should not happen as this application tags every track) are left untouched.

## Choosing a MusicBrainz release

CD layout identifies a disc ID, but the same layout can point to multiple releases, which can be both geographic differences and re-releases. By default it grabs the first one, but you can choose manually:

```sh
audio-cd-ripper --list-releases  # Choose with ↑/↓, Enter to select, Esc to cancel
```

This will give an interactive list where you can choose a specific version based on the year, area and barcode.

## Install from crates.io

You can install it directly from [crates.io](https://crates.io/crates/audio-cd-ripper):

```sh
cargo install audio-cd-ripper
```

Run `audio-cd-ripper help` (or `--help`, `-h`) for usage, options, and examples. With an audio CD inserted, start a rip with:

```sh
audio-cd-ripper
```

## Run from source

If you want to run from source, clone this repository and run the application (you will need to have [Rust installed](https://www.rust-lang.org/tools/install)):

```sh
git clone git@github.com:Bloomca/audio-cd-ripper.git
cd .\audio-cd-ripper\ # (on Windows)
cargo run
```

The ripper lists drives with readable audio CDs and uses the first one. If more than one is available, it prints a `--disk` command for each choice. The output will look something like this:

```sh
user@mac:~/projects/audo-cd-ripper % cargo run
Using audio CD drive: disk4
MusicBrainz Disc ID: pT9QJuVCB.sW2mIKmcUC7LK9ChU- (https://musicbrainz.org/cdtoc/pT9QJuVCB.sW2mIKmcUC7LK9ChU-)

5 releases match this Disc ID exactly.
Using the first candidate: Lana Del Rey — Honeymoon | XE | 2015-09-18 | barcode 602547488305
Other available releases:
  Lana Del Rey — Honeymoon | MX | 2015-09-18 | barcode 602547488305
  ...
To choose interactively, run: audio-cd-ripper --list-releases

Tracks on this disc: 14
Creating new folder for the album: /Users/vsevolodzaikov/projects/personal/audio-cd-ripper/Honeymoon

Writing track #1: Honeymoon -> Honeymoon.flac
  Reading and encoding: [05:51 / 05:51] 100.0%
  Successfully added metadata
  Successfully wrote the track #1: Honeymoon

...

Writing track #14: Don't Let Me Be Misunderstood -> Don't Let Me Be Misunderstood.flac
  Reading and encoding: [03:04 / 03:04] 100.0%
  Successfully added metadata
  Successfully wrote the track #14: Don’t Let Me Be Misunderstood
Cover art saved to: /Users/vsevolodzaikov/projects/personal/audio-cd-ripper/Honeymoon/folder.jpg
Successfully saved the album data
Success!
```

It fetches a cover art if possible, and adds important [Vorbis comment](https://en.wikipedia.org/wiki/Vorbis_comment) metadata for artist, album, track number, track title, etc. It should be recognized correctly by any major music players, like [Foobar2000](https://www.foobar2000.org/).

## Why build it?

Just for fun. I already built [a library](https://github.com/Bloomca/rust-cd-da-reader) to read the CD-DA data, so the only missing piece is to write a music player :)
