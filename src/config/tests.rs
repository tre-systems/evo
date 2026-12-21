use super::*;

#[test]
fn test_default_config() {
    let cfg = SimulationConfig::default();
    assert_eq!(cfg.habitat, HabitatMode::TidalPool);
    assert!(cfg.max_population >= cfg.initial_organisms);
    assert!(cfg.initial_organisms > cfg.rescue_floor);
    assert!((cfg.sunlight - 1.0).abs() < 1e-6);
    assert!((cfg.nutrients - 1.0).abs() < 1e-6);
}

#[test]
fn test_habitat_mode_roundtrip() {
    for mode in [
        HabitatMode::TidalPool,
        HabitatMode::AbyssalGradient,
        HabitatMode::OpenPelagic,
        HabitatMode::PrimordialSoup,
    ] {
        assert_eq!(HabitatMode::from_u32(mode.as_u32()), mode);
    }
    assert_eq!(HabitatMode::from_u32(99), HabitatMode::TidalPool);
}

#[test]
fn test_config_serialization_roundtrip() {
    let mut cfg = SimulationConfig::browser_default();
    cfg.habitat = HabitatMode::AbyssalGradient;
    cfg.mutation_scale = 1.4;
    let json = serde_json::to_string(&cfg).expect("serialize config");
    let decoded: SimulationConfig = serde_json::from_str(&json).expect("deserialize config");
    assert_eq!(cfg, decoded);
}
