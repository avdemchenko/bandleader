use std::process::Command;

#[test]
fn cli_with_git_openspec_and_offline_providers() {
    let result = Command::new("python3")
        .args([
            "-m",
            "unittest",
            "discover",
            "-s",
            "tests",
            "-p",
            "test_cycle.py",
            "-v",
        ])
        .env("BANDLEADER_TEST_BIN", env!("CARGO_BIN_EXE_bandleader"))
        .status()
        .expect("Python 3 is required for the offline CLI fixtures");
    assert!(result.success());
}
