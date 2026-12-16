//! Cutting of a stream of interleaved samples into the frames an audio
//! encoder takes: what the AAC encoder of the recorder and the Opus encoder
//! of the editor (`clipper-edit`) share.

/// Sends the samples held in `pending` followed by `input` to `send`, one
/// whole frame of `frame_len` values at a time (interleaved: samples per
/// frame × channels), in order. What is left, less than a frame, is kept in
/// `pending` for the next call: the frames do not depend on how the samples
/// are cut into calls.
///
/// `pending` must hold less than a frame, as this function leaves it. An
/// error of `send` is returned at once; the frame it refused is lost.
///
/// `frame_len` must not be 0 (a bug of the caller: a debug build stops; a
/// release build keeps every sample in `pending`, and sends nothing).
pub fn split_frames<E>(
    pending: &mut Vec<f32>,
    input: &[f32],
    frame_len: usize,
    mut send: impl FnMut(&[f32]) -> Result<(), E>,
) -> Result<(), E> {
    debug_assert!(frame_len > 0, "split_frames: a frame of 0 values");
    if frame_len == 0 {
        // No frame size: nothing can be cut.
        pending.extend_from_slice(input);
        return Ok(());
    }
    let mut input = input;
    // Complete the pending partial frame first.
    if !pending.is_empty() {
        let take = frame_len.saturating_sub(pending.len()).min(input.len());
        pending.extend_from_slice(&input[..take]);
        input = &input[take..];
        if pending.len() < frame_len {
            return Ok(());
        }
        let sent = send(pending);
        pending.clear();
        sent?;
    }
    let mut chunks = input.chunks_exact(frame_len);
    for chunk in &mut chunks {
        send(chunk)?;
    }
    pending.extend_from_slice(chunks.remainder());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The values `from..to`, each worth its position.
    fn ramp(from: usize, to: usize) -> Vec<f32> {
        (from..to).map(|i| i as f32).collect()
    }

    /// Pushes `ramp(0, total)` in calls of `chunk` values; returns the
    /// frames sent and what is left pending.
    fn split(total: usize, chunk: usize, frame_len: usize) -> (Vec<Vec<f32>>, Vec<f32>) {
        let mut pending = Vec::new();
        let mut frames: Vec<Vec<f32>> = Vec::new();
        for input in ramp(0, total).chunks(chunk) {
            split_frames(&mut pending, input, frame_len, |frame| {
                frames.push(frame.to_vec());
                Ok::<(), ()>(())
            })
            .unwrap();
            assert!(pending.len() < frame_len, "{} pending", pending.len());
        }
        (frames, pending)
    }

    #[test]
    fn whole_frames_are_sent_in_order_and_the_rest_is_kept() {
        let (frames, pending) = split(20, 20, 8);
        assert_eq!(frames, [ramp(0, 8), ramp(8, 16)]);
        assert_eq!(pending, ramp(16, 20));

        // Exactly whole frames: nothing is kept.
        let (frames, pending) = split(16, 16, 8);
        assert_eq!(frames, [ramp(0, 8), ramp(8, 16)]);
        assert!(pending.is_empty());

        // Less than a frame: nothing is sent.
        let (frames, pending) = split(5, 5, 8);
        assert!(frames.is_empty());
        assert_eq!(pending, ramp(0, 5));
    }

    #[test]
    fn the_frames_do_not_depend_on_the_calls() {
        let (reference, rest) = split(100, 100, 8);
        assert_eq!(reference.len(), 12);
        assert_eq!(rest, ramp(96, 100));
        for chunk in [1, 2, 3, 7, 8, 9, 16, 50, 99] {
            let (frames, pending) = split(100, chunk, 8);
            assert_eq!(frames, reference, "calls of {chunk}");
            assert_eq!(pending, rest, "calls of {chunk}");
        }
    }

    #[test]
    fn an_empty_input_sends_nothing() {
        let mut pending = ramp(0, 3);
        let mut sent = 0;
        split_frames(&mut pending, &[], 8, |_| {
            sent += 1;
            Ok::<(), ()>(())
        })
        .unwrap();
        assert_eq!(sent, 0);
        assert_eq!(pending, ramp(0, 3));
    }

    #[test]
    fn an_error_of_send_stops_the_cutting() {
        let mut pending = ramp(0, 3);
        let mut sent = 0;
        let result = split_frames(&mut pending, &ramp(3, 40), 8, |_| {
            sent += 1;
            if sent == 2 { Err("refused") } else { Ok(()) }
        });
        assert_eq!(result, Err("refused"));
        assert_eq!(sent, 2);
    }
}
