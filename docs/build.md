# Build from source

[← Back to the README](../README.md)

You need [Rust](https://rustup.rs).

```sh
cargo test
sh packaging/build-app.sh   # creates dist/X Raw Lab.app and its zip
```

For Android, you also need the Android SDK and NDK, and
[cargo-ndk](https://github.com/bbqsrc/cargo-ndk):

```sh
sh android/build.sh
```

To publish a version, update `version` in `Cargo.toml`, commit, then push a
matching tag. GitHub Actions builds both apps and creates the release.

```sh
git tag v1.2.3
git push origin main v1.2.3
```

For an Android-only version, tag `android-v1.2.3` instead: it does not replace
the latest Mac release.
