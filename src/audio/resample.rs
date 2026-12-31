/// Lightweight stateful linear resampler + channel converter.
///
/// Converts arbitrary input `(src_rate, src_channels)` interleaved `f32` frames
/// into stereo `dst_rate` interleaved `f32` frames for the internal mixer bus.
#[derive(Debug, Clone)]
pub struct StereoResampler {
    src_rate: u32,
    dst_rate: u32,
    src_channels: usize,
    phase: f64,
    prev_l: f32,
    prev_r: f32,
    has_prev: bool,
}

impl StereoResampler {
    pub fn new(src_rate: u32, src_channels: usize, dst_rate: u32) -> Self {
        Self {
            src_rate: src_rate.max(1),
            dst_rate: dst_rate.max(1),
            src_channels: src_channels.max(1),
            phase: 0.0,
            prev_l: 0.0,
            prev_r: 0.0,
            has_prev: false,
        }
    }

    /// Extract stereo `(L, R)` from a single interleaved frame with `src_channels`.
    #[inline]
    fn frame_to_stereo(&self, frame: &[f32]) -> (f32, f32) {
        match self.src_channels {
            1 => {
                let s = frame[0];
                (s, s)
            }
            _ => (frame[0], frame[1]),
        }
    }

    /// Convert an interleaved input slice into interleaved stereo output at `dst_rate`.
    pub fn process(&mut self, input: &[f32], out: &mut Vec<f32>) {
        out.clear();
        let num_frames = input.len() / self.src_channels;
        if num_frames == 0 {
            return;
        }

        // Fast path: identical sample rate.
        if self.src_rate == self.dst_rate {
            out.reserve(num_frames * 2);
            for i in 0..num_frames {
                let frame = &input[i * self.src_channels..(i + 1) * self.src_channels];
                let (l, r) = self.frame_to_stereo(frame);
                out.push(l);
                out.push(r);
            }
            let last_start = (num_frames - 1) * self.src_channels;
            let (l, r) = self.frame_to_stereo(&input[last_start..last_start + self.src_channels]);
            self.prev_l = l;
            self.prev_r = r;
            self.has_prev = true;
            return;
        }

        let ratio = self.src_rate as f64 / self.dst_rate as f64;
        let est_out_frames = ((num_frames as f64) / ratio).ceil() as usize + 2;
        out.reserve(est_out_frames * 2);

        if !self.has_prev {
            let (l0, r0) = self.frame_to_stereo(&input[0..self.src_channels]);
            self.prev_l = l0;
            self.prev_r = r0;
            self.has_prev = true;
        }

        // Virtual stream indices:
        // index 0 -> (prev_l, prev_r)
        // index 1..=num_frames -> input frame 0..(num_frames - 1)
        let max_pos = num_frames as f64;
        while self.phase < max_pos {
            let idx = self.phase.floor() as usize;
            let frac = (self.phase - idx as f64) as f32;

            let (l0, r0) = if idx == 0 {
                (self.prev_l, self.prev_r)
            } else {
                let s = (idx - 1) * self.src_channels;
                self.frame_to_stereo(&input[s..s + self.src_channels])
            };

            let next_idx = idx + 1;
            let (l1, r1) = if next_idx <= num_frames {
                let s = (next_idx - 1) * self.src_channels;
                self.frame_to_stereo(&input[s..s + self.src_channels])
            } else {
                (l0, r0)
            };

            out.push(l0 + (l1 - l0) * frac);
            out.push(r0 + (r1 - r0) * frac);
            self.phase += ratio;
        }

        self.phase -= max_pos;
        let last_start = (num_frames - 1) * self.src_channels;
        let (l, r) = self.frame_to_stereo(&input[last_start..last_start + self.src_channels]);
        self.prev_l = l;
        self.prev_r = r;
    }
}

/// Convert interleaved stereo `f32` samples to a target channel count (e.g. mono or stereo).
#[inline]
pub fn write_stereo_to_channels(l: f32, r: f32, dst_frame: &mut [f32]) {
    match dst_frame.len() {
        0 => {}
        1 => dst_frame[0] = 0.5 * (l + r),
        2 => {
            dst_frame[0] = l;
            dst_frame[1] = r;
        }
        _ => {
            dst_frame[0] = l;
            dst_frame[1] = r;
            for sample in &mut dst_frame[2..] {
                *sample = 0.0;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mono_to_stereo_same_rate() {
        let mut r = StereoResampler::new(48_000, 1, 48_000);
        let mut out = Vec::new();
        r.process(&[0.25, -0.5, 0.75], &mut out);
        assert_eq!(out, vec![0.25, 0.25, -0.5, -0.5, 0.75, 0.75]);
    }

    #[test]
    fn upsample_44100_to_48000_length() {
        let mut r = StereoResampler::new(44_100, 2, 48_000);
        let input = vec![0.5f32; 441 * 2]; // 10 ms at 44.1kHz stereo
        let mut out = Vec::new();
        r.process(&input, &mut out);
        let out_frames = out.len() / 2;
        assert!((478..=482).contains(&out_frames), "got {out_frames} frames");
    }
}
