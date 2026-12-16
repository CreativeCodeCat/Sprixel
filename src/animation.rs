//! Animation: frames and their durations, frame reordering, and playback.

use crate::app::App;
use crate::doc::Sprite;

pub const DURATIONS: [u32; 8] = [40, 50, 80, 100, 150, 200, 300, 500];

impl Sprite {
    pub fn move_frame(&mut self, from: usize, to: usize) {
        let f = self.frames.remove(from);
        self.frames.insert(to, f);
    }
}

impl App {
    /// Advances the current frame by `dt_ms` of playback time.
    pub(crate) fn advance_playback(&mut self, dt_ms: f64) {
        if !self.playing {
            return;
        }
        if self.doc.frames.len() < 2 {
            self.playing = false;
            return;
        }
        self.play_acc += dt_ms;
        loop {
            let dur = self.doc.frames[self.frame].duration as f64;
            if self.play_acc < dur {
                break;
            }
            self.play_acc -= dur;
            if self.frame + 1 < self.doc.frames.len() {
                self.frame += 1;
            } else if self.looping {
                self.frame = 0;
            } else {
                self.playing = false;
                self.play_acc = 0.0;
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Cmd;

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
