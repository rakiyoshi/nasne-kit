pub mod nasne {
    // The generator emits empty streaming dispatch matches for unary-only services.
    // It also spells out the derivable default of enums.
    #[allow(clippy::derivable_impls, clippy::match_single_binding)]
    pub mod v1 {
        include!("gen/buffa/nasne.v1.rs");
        include!("gen/connect/nasne.v1.rs");
    }
}
