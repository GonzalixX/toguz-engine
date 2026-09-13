//! Prints `Weights::default()` in the flat YAML format of ADR 0012.
fn main() {
    print!("{}", tk_eval::Weights::default().to_yaml());
}
