//! Compiles the preamp's engine, which is C++, into the app. The web build has none of it.

fn main() {
    println!("cargo:rerun-if-changed=cpp");
    println!("cargo:rerun-if-env-changed=ORION_GUITAR_AVX2");
    let env = |name: &str| std::env::var(name).unwrap_or_default();
    if env("CARGO_CFG_TARGET_ARCH") == "wasm32" {
        return;
    }
    let mut b = cc::Build::new();
    b.cpp(true).std("c++17").include("cpp/dsp").file("cpp/preamp.cpp");
    for name in ["Preamp", "Common/Circuit", "Neve1272/NovaCircuit", "Neve1272/NovaEngine", "API2520/AstriaCircuit", "API2520/AstriaEngine"] {
        b.file(format!("cpp/dsp/{name}.cpp"));
    }
    // Too slow to be played without it, even in a debug build.
    b.opt_level(3).define("NDEBUG", None).define("NOMINMAX", None).warnings(false);
    let msvc = env("CARGO_CFG_TARGET_ENV") == "msvc";
    if msvc {
        // The solver counts on its small functions being put in place.
        b.flag("/utf-8").flag("/EHsc").flag("/Ob3");
    }
    // As the guitar rig's engine: an app built on a computer that has AVX2 needs one that has it, and ORION_GUITAR_AVX2=0
    // builds one for any.
    if wants_avx2(&env) {
        if msvc {
            b.flag("/arch:AVX2");
        } else {
            b.flag("-mavx2").flag("-mfma");
        }
    }
    b.compile("orion_vintage_preamp");
}

fn wants_avx2(env: &dyn Fn(&str) -> String) -> bool {
    if env("CARGO_CFG_TARGET_ARCH") != "x86_64" {
        return false;
    }
    match env("ORION_GUITAR_AVX2").as_str() {
        "0" => false,
        "" => env("HOST") == env("TARGET") && this_computer_has_avx2(),
        _ => true,
    }
}

#[cfg(target_arch = "x86_64")]
fn this_computer_has_avx2() -> bool {
    std::is_x86_feature_detected!("avx2") && std::is_x86_feature_detected!("fma")
}

#[cfg(not(target_arch = "x86_64"))]
fn this_computer_has_avx2() -> bool {
    false
}
