//! Smoke test verifying the workspace wiring: `tk-tests` can depend on and
//! link against `tk-core`.

#[test]
fn tk_core_crate_name_is_correct() {
    assert_eq!(tk_core::CRATE_NAME, "tk-core");
}
