cargo run -- --export-map docs/world-map.png
# Balance report: simulated fights against every zone and boss (about a minute)
cargo test balance_report --release -- --ignored --nocapture
# Suggests each boss's HP multiplier for a ~60% fight at its zone's level
cargo test balance_tune --release -- --ignored --nocapture
