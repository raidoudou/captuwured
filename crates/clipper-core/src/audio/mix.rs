//! Mixing of audio tracks.

/// Adds `src` into `dst` sample by sample, then clamps each result to [-1, 1].
///
/// Both slices hold the same stretch of interleaved stereo samples and must have
/// the same length; with different lengths (a bug in the caller, caught in debug
/// builds) only the common prefix is mixed.
pub fn mix_into(dst: &mut [f32], src: &[f32]) {
    debug_assert_eq!(
        dst.len(),
        src.len(),
        "mixed tracks must have the same length"
    );
    for (d, s) in dst.iter_mut().zip(src) {
        *d = (*d + s).clamp(-1.0, 1.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sum_is_clamped_to_one() {
        let mut dst = vec![0.8, -0.8, 0.25, 0.0];
        mix_into(&mut dst, &[0.8, -0.8, 0.5, -0.5]);
        assert_eq!(dst, vec![1.0, -1.0, 0.75, -0.5]);
    }
}
