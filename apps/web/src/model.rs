//! The shared types and rules, plus what only the web app needs.

pub use multiplay_core::*;

/// Maps the two linear sliders to the player's volume. Hearing is roughly
/// logarithmic, so without the curve everything interesting happens below 20.
pub fn effective_volume(video: u8, master: u8) -> u8 {
    const STEEPNESS: f64 = 4.0;
    let linear = f64::from(video.min(100)) / 100.0;
    let curved = (linear * STEEPNESS).exp_m1() / STEEPNESS.exp_m1();
    (curved * f64::from(master.min(100))).round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_is_curved_and_scaled() {
        assert_eq!(effective_volume(0, 100), 0);
        assert_eq!(effective_volume(100, 100), 100);
        assert_eq!(effective_volume(100, 40), 40);
        assert!(effective_volume(50, 100) < 20);
    }
}
