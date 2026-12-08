#![forbid(unsafe_code)]
fn main() {
    let outs = multi_monitor::live();
    let conn = multi_monitor::connected(&outs);
    println!("outputs={} connected={}", outs.len(), conn.len());
    for o in multi_monitor::layout(&outs) {
        println!(
            "{} {}x{}+{}+{}mm?{}x{} primary={} modes={} current={:?}",
            o.name,
            o.width_px.unwrap_or(0),
            o.height_px.unwrap_or(0),
            o.x.unwrap_or(0),
            o.y.unwrap_or(0),
            o.width_mm.unwrap_or(0),
            o.height_mm.unwrap_or(0),
            o.primary,
            o.modes.len(),
            o.current_mode
        );
    }
    if let Some((x, y, w, h)) = multi_monitor::bounds(&outs) {
        println!("desktop bounds: {}x{}+{}+{}", w, h, x, y);
    }
}
