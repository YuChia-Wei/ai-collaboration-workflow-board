//! DT-06. Use the regular system allocator for native and Memcheck runs.
#[path = "support/lifetime.rs"]
mod lifetime;
mod support;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    lifetime::run(|_, _| {})
}
