//! Tests moved out of `src/gpu/open.rs`.

use omsi_render::testing::internals::gpu::open::*;

fn fallback(adapter: &str, msaa: u32, basic: bool, build: &str) -> Fallback {
    Fallback {
        adapter: adapter.to_string(),
        msaa,
        basic,
        build: build.to_string(),
    }
}

#[test]
fn a_remembered_fallback_is_read_back() {
    let e = parse_fallbacks(
        "Adreno (TM) 830 (Gl)|1|1|abc1234 2026-12-13 10:09\nNVIDIA | odd (Vulkan)|4|0|def5678+ 2026-12-12 09:00\nbroken\n",
    );
    assert_eq!(
        e,
        vec![
            fallback("Adreno (TM) 830 (Gl)", 1, true, "abc1234 2026-12-13 10:09"),
            fallback(
                "NVIDIA | odd (Vulkan)",
                4,
                false,
                "def5678+ 2026-12-12 09:00"
            ),
        ]
    );
}

/// A line written before the build was kept (`adapter|msaa|basic`) is forgotten: such a
/// line held an RTX 4070 Ti on the basic pipelines, without Enhanced's sun shadows, for
/// every build after the one that once failed there.
#[test]
fn a_fallback_without_its_build_is_forgotten() {
    assert!(parse_fallbacks("NVIDIA GeForce RTX 4070 Ti (Dx12)|1|1\n").is_empty());
}
