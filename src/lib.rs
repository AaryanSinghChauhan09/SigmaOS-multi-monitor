#![forbid(unsafe_code)]
//! SigmaOS-multi-monitor — xrandr output/mode inventory.
//!
//! Parses `xrandr` (full, not --listmonitors) into connected
//! outputs, available modes, current mode, and position —
//! for multi-monitor layout tools.

/// One monitor output.
#[derive(Debug, Clone)]
pub struct Output {
    pub name: String, // eDP-1, HDMI-1
    pub connected: bool,
    pub primary: bool,
    pub current_mode: Option<String>,
    pub width_px: Option<u32>,
    pub height_px: Option<u32>,
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub width_mm: Option<u32>,
    pub height_mm: Option<u32>,
    pub modes: Vec<Mode>,
}

/// One video mode.
#[derive(Debug, Clone, PartialEq)]
pub struct Mode {
    pub name: String,   // "1920x1080"
    pub rate_hz: f64,   // refresh from xrandr rate field
    pub clock_mhz: f64, // 0 when timing block absent
    pub h_active: u32,
    pub h_sync: u32,
    pub h_total: u32,
    pub v_active: u32,
    pub v_sync: u32,
    pub v_total: u32,
    pub interlaced: bool,
    pub has_timing: bool,
}

impl Mode {
    pub fn refresh(&self) -> f64 {
        if self.has_timing && self.h_total > 0 && self.v_total > 0 {
            self.clock_mhz * 1_000_000.0 / (self.h_total as f64 * self.v_total as f64)
        } else {
            self.rate_hz
        }
    }
}

/// Parse one mode line:
/// "  1920x1080     60.02*+ 148.50  1920 2008 2052 2200  1080 1084 1089 1125"
/// name, refresh(+flags), pixel-clock MHz, then h/v timing numbers.
pub fn parse_mode(line: &str) -> Option<Mode> {
    let t = line.trim();
    let mut it = t.split_whitespace();
    let name = it.next()?.to_string();
    if !name.contains('x') {
        return None;
    }
    let rate_s = it.next()?; // "60.02*+" or "60.00"
    let rate_hz: f64 = rate_s.trim_end_matches(&['*', '+', 'i'][..]).parse().ok()?;
    let interlaced = name.ends_with('i') || rate_s.ends_with('i');
    // optional pixel-clock + timing block (absent on some drivers)
    let clock_mhz: f64 = it.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
    let nums: Vec<u32> = it.filter_map(|s| s.parse().ok()).collect();
    let has_timing = nums.len() >= 8 && clock_mhz > 0.0;
    Some(Mode {
        name,
        rate_hz,
        clock_mhz,
        h_active: if has_timing { nums[0] } else { 0 },
        h_sync: if has_timing { nums[1] } else { 0 },
        h_total: if has_timing { nums[3] } else { 0 },
        v_active: if has_timing { nums[4] } else { 0 },
        v_sync: if has_timing { nums[5] } else { 0 },
        v_total: if has_timing { nums[7] } else { 0 },
        interlaced,
        has_timing,
    })
}

/// Parse full xrandr output.
pub fn parse_xrandr(text: &str) -> Vec<Output> {
    let mut outs: Vec<Output> = Vec::new();
    let mut cur: Option<usize> = None;
    for line in text.lines() {
        // output header: "eDP-1 connected primary 1920x1080+0+0 (normal...) 344mm x 194mm"
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        // mode lines are deeply indented
        if line.starts_with("  ") && !t.contains("connected") && !t.contains("disconnected") {
            if let Some(m) = parse_mode(t) {
                if let Some(i) = cur {
                    outs[i].modes.push(m);
                }
            }
            continue;
        }
        let mut it = t.split_whitespace();
        let name = it.next().unwrap_or("").to_string();
        if name.is_empty() || name == "Screen" {
            continue;
        }
        let conn = it.next().unwrap_or("");
        if conn != "connected" && conn != "disconnected" && conn != "unknown" {
            continue;
        }
        let mut primary = false;
        let mut rest: Vec<&str> = Vec::new();
        for tok in it {
            if tok == "primary" {
                primary = true;
            } else {
                rest.push(tok);
            }
        }
        // geometry "1920x1080+0+0" if connected
        let mut out = Output {
            name,
            connected: conn == "connected",
            primary,
            current_mode: None,
            width_px: None,
            height_px: None,
            x: None,
            y: None,
            width_mm: None,
            height_mm: None,
            modes: vec![],
        };
        if out.connected {
            // geometry token: "1920x1080+0+0" possibly with trailing ")"
            for tok in &rest {
                let tok = tok.trim_end_matches(')');
                if !tok.contains('x') || !tok.contains('+') {
                    continue;
                }
                let mut segs = tok.split('+');
                let res = segs.next().unwrap_or("");
                let x = segs.next().and_then(|v| v.parse().ok()).unwrap_or(0);
                let y = segs.next().and_then(|v| v.parse().ok()).unwrap_or(0);
                if let Some((w, h)) = res.split_once('x') {
                    if let (Ok(w), Ok(h)) = (w.parse(), h.parse()) {
                        out.width_px = Some(w);
                        out.height_px = Some(h);
                        out.x = Some(x);
                        out.y = Some(y);
                        out.current_mode = Some(format!("{w}x{h}"));
                        break;
                    }
                }
            }
            // physical size "344mm x 194mm" at end of line
            let joined = rest.join(" ");
            if let Some(pos) = joined.find("mm x ") {
                let left = joined[..pos]
                    .rsplit(' ')
                    .next()
                    .unwrap_or("")
                    .trim_end_matches("mm");
                let right = joined[pos + 5..]
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .trim_end_matches("mm");
                out.width_mm = left.parse().ok();
                out.height_mm = right.parse().ok();
            }
        }
        outs.push(out);
        cur = Some(outs.len() - 1);
    }
    outs
}

/// Live xrandr parse.
pub fn live() -> Vec<Output> {
    let Ok(out) = std::process::Command::new("xrandr").output() else {
        return vec![];
    };
    if !out.status.success() {
        return vec![];
    }
    parse_xrandr(&String::from_utf8_lossy(&out.stdout))
}

/// Connected outputs only.
pub fn connected(outs: &[Output]) -> Vec<&Output> {
    outs.iter().filter(|o| o.connected).collect()
}

/// Layout: sorted by x position.
pub fn layout(outs: &[Output]) -> Vec<&Output> {
    let mut c = connected(outs);
    c.sort_by_key(|o| o.x.unwrap_or(0));
    c
}

/// Total desktop bounds.
pub fn bounds(outs: &[Output]) -> Option<(i32, i32, u32, u32)> {
    let c = connected(outs);
    if c.is_empty() {
        return None;
    }
    let mut min_x = i32::MAX;
    let mut min_y = i32::MAX;
    let mut max_x = i32::MIN;
    let mut max_y = i32::MIN;
    for o in c {
        let x = o.x.unwrap_or(0);
        let y = o.y.unwrap_or(0);
        let w = o.width_px.unwrap_or(0) as i32;
        let h = o.height_px.unwrap_or(0) as i32;
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x + w);
        max_y = max_y.max(y + h);
    }
    Some((min_x, min_y, (max_x - min_x) as u32, (max_y - min_y) as u32))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_mode_line() {
        let m =
            parse_mode("  1920x1080     60.02*+ 148.50  1920 2008 2052 2200  1080 1084 1089 1125")
                .unwrap();
        assert_eq!(m.name, "1920x1080");
        assert!((m.clock_mhz - 148.5).abs() < 0.01);
        assert_eq!(m.h_active, 1920);
        assert!((m.refresh() - 60.0).abs() < 0.1);
    }

    #[test]
    fn parse_output() {
        let t = "Screen 0: minimum 320 x 200, current 3840 x 1080, maximum 16384 x 16384\n\
eDP-1 connected primary 1920x1080+0+0 (normal left inverted right x axis y axis) 344mm x 194mm\n   1920x1080     60.02*+  148.50  2000 1180 1214 1264 1364  1080 1083 1088 1111 1118\n   1680x1050     59.95    146.25  1792 1848 1872 1904  1050 1053 1059 1088 1089\nHDMI-1 disconnected (normal left inverted right x axis y axis)\n";
        let v = parse_xrandr(t);
        assert_eq!(v.len(), 2);
        assert!(v[0].connected && v[0].primary);
        assert_eq!(v[0].width_px, Some(1920));
        assert_eq!(v[0].x, Some(0));
        assert_eq!(v[0].width_mm, Some(344));
        assert_eq!(v[0].modes.len(), 2);
        assert!(!v[1].connected);
    }
}
