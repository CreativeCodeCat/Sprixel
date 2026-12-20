//! Animation: frames and their durations, frame reordering, and playback.

use std::ops::Range;

use crate::app::App;
use crate::doc::Sprite;

/// Moves a playhead on by `dt_ms` through `range`, the frames being played. Returns false when playback
/// stops at the end of the range.
fn step(doc: &Sprite, frame: &mut usize, acc: &mut f64, dt_ms: f64, looping: bool, range: Range<usize>) -> bool {
    if range.len() < 2 {
        return false;
    }
    *acc += dt_ms;
    loop {
        let dur = doc.frames[*frame].duration as f64;
        if *acc < dur {
            return true;
        }
        *acc -= dur;
        if *frame + 1 < range.end {
            *frame += 1;
        } else if looping {
            *frame = range.start;
        } else {
            *acc = 0.0;
            return false;
        }
    }
}

impl Sprite {
    pub fn move_frame(&mut self, from: usize, to: usize) {
        let f = self.frames.remove(from);
        self.frames.insert(to, f);
    }
}

impl App {
    /// Advances the Frames playback by `dt_ms`.
    pub(crate) fn advance_playback(&mut self, dt_ms: f64) {
        let range = self.play_range();
        if self.playing && !step(&self.doc, &mut self.frame, &mut self.play_acc, dt_ms, self.looping, range) {
            self.playing = false;
        }
    }

    /// Advances the Preview's own playback by `dt_ms`. It has its own frame, so it doesn't move the Frames.
    pub(crate) fn advance_preview(&mut self, dt_ms: f64) {
        let range = self.play_range();
        if self.preview_playing
            && !step(&self.doc, &mut self.preview_frame, &mut self.preview_acc, dt_ms, self.looping, range)
        {
            self.preview_playing = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Cmd;

    #[test]
    fn playback_stays_inside_the_current_animation() {
        let mut app = App::new();
        app.run(Cmd::FrameNew);
        app.doc.add_animation(100);
        app.frame = 2;
        app.run(Cmd::FrameNew);
        app.frame = app.doc.anim_range(1).start;
        assert_eq!(app.frame, 2);
        app.looping = true;
        app.run(Cmd::PlayToggle);
        app.tick(150.0);
        app.tick(150.0);
        app.tick(150.0);
        assert!(app.playing);
        assert!((2..4).contains(&app.frame), "it loops over frames 3 and 4 only, not {}", app.frame);
    }

    #[test]
    fn preview_playback_is_independent_of_the_frames() {
        let mut app = App::new();
        app.run(Cmd::FrameNew);
        app.run(Cmd::FrameNew);
        app.run(Cmd::FrameFirst);
        app.looping = true;
        // The Preview plays on its own: the Frames stay on frame 1.
        app.run(Cmd::PreviewPlayToggle);
        app.tick(150.0);
        assert_eq!(app.frame, 0, "the Frames don't move");
        assert!(app.preview_playing);
        assert_eq!(app.preview_frame, 1);
        // The Frames play on their own: the Preview stops where it was.
        app.run(Cmd::PreviewPlayToggle);
        app.run(Cmd::PlayToggle);
        app.tick(150.0);
        assert_eq!(app.frame, 1);
        assert!(!app.preview_playing);
        assert_eq!(app.preview_frame, 1, "the Preview's frame stays where it stopped");
    }

    #[test]
    fn playback_advances_and_stops() {
        let mut app = App::new();
        app.run(Cmd::FrameNew);
        app.run(Cmd::FrameFirst);
        app.looping = false;
        app.run(Cmd::PlayToggle);
        app.tick(150.0);
        assert_eq!(app.frame, 1);
        app.tick(150.0);
        assert!(!app.playing);
    }
}
