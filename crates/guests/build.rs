//! Compiles the guests, which are C++, into the app. The web build has none of them.

fn main() {
    println!("cargo:rerun-if-changed=cpp");
    if std::env::var("CARGO_CFG_TARGET_ARCH").is_ok_and(|a| a == "wasm32") {
        return;
    }
    let mut b = cc::Build::new();
    b.cpp(true).std("c++20").include("cpp").include("cpp/shim").include("cpp/this-is-the-voice");
    for name in ["guests", "tube", "voice", "mastering", "skunk"] {
        b.file(format!("cpp/{name}.cpp"));
    }
    for name in ["AutoLevel", "ColorEffects", "DeEsser", "Echo", "Reverb", "ToneEq", "VoiceCompressor"] {
        b.file(format!("cpp/this-is-the-voice/dsp/{name}.cpp"));
    }
    b.file("cpp/this-is-the-voice/engine/Engine.cpp");
    let amps = std::fs::read_dir("cpp/skunk/amps").into_iter().flatten().flatten().map(|f| f.path());
    b.files(amps.filter(|f| f.extension().is_some_and(|e| e == "cpp")));
    // Too slow to be played without it, even in a debug build.
    b.opt_level(3).define("NDEBUG", None).define("NOMINMAX", None).define("_USE_MATH_DEFINES", None).warnings(false);
    b.flag_if_supported("/utf-8").flag_if_supported("/EHsc").flag_if_supported("/bigobj").flag_if_supported("-fno-math-errno");
    b.compile("orion_guests");
}
