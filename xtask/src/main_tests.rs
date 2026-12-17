use super::*;

#[test]
fn release_by_default() {
    assert_eq!(
        build_args(&[]).unwrap(),
        ["build", "--package", "oterm", "--release"]
    );
}

#[test]
fn debug_target_in_either_order() {
    for options in [
        ["--debug", "--target", WINDOWS],
        ["--target", WINDOWS, "--debug"],
    ] {
        assert_eq!(
            build_args(&options).unwrap(),
            ["build", "--package", "oterm", "--target", WINDOWS]
        );
    }
}

#[test]
fn rejects_invalid_options() {
    for options in [
        &["--target"][..],
        &["--target", "--debug"],
        &["--debug", "--debug"],
        &["--other"],
    ] {
        assert!(build_args(options).is_err());
    }
}
