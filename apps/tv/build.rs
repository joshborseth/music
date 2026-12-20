fn main() {
    slint_build::compile("ui/app.slint").unwrap();
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android") {
        compile_java();
    }
    if std::env::var_os("CARGO_FEATURE_FILM").is_some() {
        film_version();
    }
}

/// `music-film --version`: a hash over everything that decides a film's
/// pictures (the visuals' code and shaders, the analysis's decoding, the
/// scope and FFT), so a film rendered by a different engine never passes
/// for the same one. Only with `--features film`.
fn film_version() {
    use std::path::{Path, PathBuf};

    fn walk(path: &Path, files: &mut Vec<PathBuf>) {
        if path.is_dir() {
            for entry in std::fs::read_dir(path).expect("read a folder").flatten() {
                walk(&entry.path(), files);
            }
        } else {
            files.push(path.to_owned());
        }
    }
    let inputs = [
        "src/visuals",
        "src/visualizer.rs",
        "src/audio/scope.rs",
        "src/catalog.rs",
        // The lyrics' letters.
        "ui/fonts/InterDisplay-ExtraBold.ttf",
    ];
    let mut files = Vec::new();
    for input in inputs {
        println!("cargo:rerun-if-changed={input}");
        walk(Path::new(input), &mut files);
    }
    // What only the TV runs draws no film's pictures: a change to it must
    // not make every film render again.
    const TV_ONLY: [&str; 6] = [
        "visuals/mod.rs",
        "visuals/film.rs",
        "visuals/film/android.rs",
        "visuals/display.rs",
        "visuals/bench.rs",
        "shaders/veil.glsl",
    ];
    files.retain(|file| !TV_ONLY.iter().any(|only| file.ends_with(only)));
    files.sort();
    // FNV-1a, 64 bits, over each file's path and bytes.
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for file in files {
        let path = file.to_string_lossy().into_owned();
        for byte in path
            .bytes()
            .chain([0])
            .chain(std::fs::read(&file).unwrap_or_default())
        {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    println!("cargo:rustc-env=MUSIC_FILM_VERSION={hash:016x}");

    // Every shader file's embedded text, by name, for `--shaders`
    // (`visuals/offline/shaders.rs`).
    let dir = Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("src/visuals/shaders");
    let mut shaders: Vec<PathBuf> = std::fs::read_dir(&dir)
        .expect("the shaders folder")
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .collect();
    shaders.sort();
    let mut table = String::from("&[\n");
    for path in shaders {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        table.push_str(&format!(
            "    ({name:?}, include_str!({:?})),\n",
            path.display().to_string()
        ));
    }
    table.push_str("]\n");
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("film_shaders.rs");
    std::fs::write(out, table).expect("write the shader table");
}

/// Compile the app's Java (`java/`) into `classes.dex` in `OUT_DIR`, which
/// `src/android_jni.rs` loads from memory: voice search and the film's plane
/// need Java listeners, and a NativeActivity app has no Java of its own. The
/// same way the vendored Slint backend builds its helper; it needs the JDK
/// and the Android SDK that building the APK needs anyway.
fn compile_java() {
    use android_build::{Dexer, JavaBuild};
    use std::path::PathBuf;

    let sources = ["java/VoiceSearch.java", "java/FilmPlane.java"];
    for source in sources {
        println!("cargo:rerun-if-changed={source}");
    }
    let out: PathBuf = std::env::var_os("OUT_DIR").unwrap().into();
    let classes = out.join("java");
    let _ = std::fs::remove_dir_all(&classes);
    std::fs::create_dir_all(&classes).expect("create the Java output folder");
    let android_jar = android_build::android_jar(None).expect("no Android platform in the SDK");
    let release = std::env::var("PROFILE").as_deref() == Ok("release");

    let javac = JavaBuild::new()
        .files(sources)
        .class_path(&android_jar)
        .classes_out_dir(&classes)
        .java_source_version(8)
        .java_target_version(8)
        .command()
        .expect("find javac")
        .args(["-encoding", "UTF-8"])
        .output()
        .expect("run javac");
    assert!(
        javac.status.success(),
        "javac failed: {}",
        String::from_utf8_lossy(&javac.stderr)
    );

    let d8 = Dexer::new()
        .android_jar(&android_jar)
        .class_path(&classes)
        .collect_classes(&classes)
        .expect("list the compiled classes")
        .release(release)
        .android_min_api(26)
        .out_dir(&out)
        .command()
        .expect("find d8")
        .output()
        .expect("run d8");
    assert!(
        d8.status.success(),
        "d8 failed: {}",
        String::from_utf8_lossy(&d8.stderr)
    );
}
