use std::process::Command;

#[test]
fn help_command_and_flags_show_the_same_usage_without_a_drive() {
    let help = |arg| {
        let output = Command::new(env!("CARGO_BIN_EXE_audio-cd-ripper"))
            .arg(arg)
            .output()
            .unwrap();
        assert!(output.status.success());
        String::from_utf8(output.stdout).unwrap()
    };
    let text = help("help");
    for flag in ["--help", "-h"] {
        assert_eq!(help(flag), text);
    }
    for option in [
        "--disk",
        "--track",
        "--out",
        "--skip-artwork",
        "--number-tracks",
        "--list-releases",
        "--release",
        "--help",
    ] {
        assert!(text.contains(option), "help is missing {option}");
    }
}

#[test]
fn bare_release_flag_points_to_the_interactive_picker() {
    let output = Command::new(env!("CARGO_BIN_EXE_audio-cd-ripper"))
        .arg("--release")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(
        String::from_utf8(output.stdout)
            .unwrap()
            .contains("To choose interactively, use --list-releases")
    );
}

#[test]
fn conflicting_release_modes_are_rejected_before_opening_a_drive() {
    for args in [
        ["--list-releases", "--release"],
        ["--release=abc", "--list-releases"],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_audio-cd-ripper"))
            .args(args)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2));
        assert!(
            String::from_utf8(output.stdout)
                .unwrap()
                .contains("Choose only one")
        );
    }
}
