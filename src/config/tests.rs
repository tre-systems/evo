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

#[test]
fn test_sanitize_f32_and_config_bounds() {
    assert_eq!(sanitize_f32(f32::NAN, 0.0, 2.0, 1.0), 1.0);
    assert_eq!(sanitize_f32(f32::INFINITY, 0.0, 2.0, 1.0), 1.0);
    assert_eq!(sanitize_f32(f32::NEG_INFINITY, 0.0, 2.0, 1.0), 1.0);
    assert_eq!(sanitize_f32(-5.0, 0.0, 2.0, 1.0), 0.0);
    assert_eq!(sanitize_f32(9.0, 0.0, 2.0, 1.0), 2.0);

    let mut cfg = SimulationConfig {
        max_population: 5000,
        initial_organisms: 2000,
        rescue_floor: 1500,
        sunlight: f32::NAN,
        nutrients: f32::INFINITY,
        mutation_scale: -10.0,
        metabolism: 99.0,
        predation: f32::NEG_INFINITY,
        current_strength: f32::NAN,
        habitat: HabitatMode::TidalPool,
    };
    cfg.sanitize();
    assert_eq!(cfg.max_population, MAX_POPULATION_LIMIT);
    assert_eq!(cfg.initial_organisms, cfg.max_population);
    assert_eq!(cfg.rescue_floor, cfg.initial_organisms);
    assert!((cfg.sunlight - 1.0).abs() < 1e-6);
    assert!((cfg.nutrients - 1.0).abs() < 1e-6);
    assert!((cfg.mutation_scale - 0.2).abs() < 1e-6);
    assert!((cfg.metabolism - 2.0).abs() < 1e-6);
    assert!((cfg.predation - 1.0).abs() < 1e-6);
    assert!((cfg.current_strength - 0.75).abs() < 1e-6);
}
