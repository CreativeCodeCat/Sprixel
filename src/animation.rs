//! Animation: frames and their durations, frame reordering, and playback.

use std::ops::Range;

use crate::app::App;
use crate::doc::{Animation, Sprite, TagDirection};

/// How the onion skin draws the frames around the current one.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum OnionMode {
    /// Each frame in its own colours, or in the tint.
    #[default]
    Normal,
    /// The frames before the current one in red, the frames after it in blue.
    RedBlue,
    /// All the frames shown, combined into one ghost.
    Merged,
}

impl OnionMode {
    /// The mode the Onion Skin dialog's button moves to next.
    pub fn cycle(self) -> Self {
        match self {
            OnionMode::Normal => OnionMode::RedBlue,
            OnionMode::RedBlue => OnionMode::Merged,
            OnionMode::Merged => OnionMode::Normal,
        }
    }

    /// The name shown in the Onion Skin dialog.
    pub fn label(self) -> &'static str {
        match self {
            OnionMode::Normal => "Normal",
            OnionMode::RedBlue => "Red/blue",
            OnionMode::Merged => "Merged",
        }
    }

    /// The name written to the settings file.
    pub fn key(self) -> &'static str {
        match self {
            OnionMode::Normal => "normal",
            OnionMode::RedBlue => "red_blue",
            OnionMode::Merged => "merged",
        }
    }

    /// The mode named in the settings file, if it is one.
    pub fn from_key(key: &str) -> Option<Self> {
        [OnionMode::Normal, OnionMode::RedBlue, OnionMode::Merged].into_iter().find(|m| m.key() == key)
    }
}

/// The frame after `frame` within `range`, for playing in `dir`. `back` records a ping-pong on its way back.
/// Returns None when playback is at its end and not looping. When `frame` is outside `range` (the tag
/// changed), playback starts again from the first frame it plays.
fn next_frame(frame: usize, range: &Range<usize>, dir: TagDirection, back: &mut bool, looping: bool) -> Option<usize> {
    let (lo, hi) = (range.start, range.end - 1);
    if frame < lo || frame > hi {
        *back = false;
        return Some(if dir == TagDirection::Reverse { hi } else { lo });
    }
    match dir {
        TagDirection::Forward if frame < hi => Some(frame + 1),
        TagDirection::Forward if looping => Some(lo),
        TagDirection::Forward => None,
        TagDirection::Reverse if frame > lo => Some(frame - 1),
        TagDirection::Reverse if looping => Some(hi),
        TagDirection::Reverse => None,
        TagDirection::PingPong if !*back && frame < hi => Some(frame + 1),
        TagDirection::PingPong if !*back => {
            *back = true;
            Some(frame - 1)
        }
        TagDirection::PingPong if frame > lo => Some(frame - 1),
        TagDirection::PingPong => {
            // Back at the start: a looping ping-pong goes forward again, otherwise the pass is over.
            *back = false;
            if looping {
                Some(frame + 1)
            } else {
                None
            }
        }
    }
}

/// The frame a playback of `range` in `dir` starts from: the last frame going backwards, otherwise the first.
pub(crate) fn start_frame(range: &Range<usize>, dir: TagDirection) -> usize {
    if dir == TagDirection::Reverse {
        range.end - 1
    } else {
        range.start
    }
}

/// Moves a playhead on by `dt_ms` through `range`, the frames being played, in `mode`: whether it loops,
/// and the tag's direction. Returns false when playback stops at the end of the range.
fn step(
    doc: &Sprite,
    frame: &mut usize,
    acc: &mut f64,
    back: &mut bool,
    dt_ms: f64,
    mode: (bool, TagDirection),
    range: Range<usize>,
) -> bool {
    if range.len() < 2 {
        return false;
    }
    let (looping, dir) = mode;
    *acc += dt_ms;
    loop {
        let dur = doc.frames[*frame].duration as f64;
        if *acc < dur {
            return true;
        }
        *acc -= dur;
        match next_frame(*frame, &range, dir, back, looping) {
            Some(next) => *frame = next,
            None => {
                *acc = 0.0;
                return false;
            }
        }
    }
}

impl Sprite {
    pub fn move_frame(&mut self, from: usize, to: usize) {
        let f = self.frames.remove(from);
        self.frames.insert(to, f);
    }

    /// Reverses the order of the frames in `range`, which must lie in one animation. Each frame keeps its
    /// own duration and picture, so the animation's length and tags stay as they are.
    pub fn reverse_frames(&mut self, range: Range<usize>) {
        self.frames[range].reverse();
    }

    /// Whether the animation section holding `frame` loops.
    pub fn loops_at(&self, frame: usize) -> bool {
        self.animations[self.anim_of(frame)].looping
    }

    /// Starts a new animation section at `frame`, which takes the frames from there to the end of its section.
    /// The new section loops as the one it was split from does. Returns false when `frame` already starts
    /// its section, so there is nothing to split.
    pub fn split_animation(&mut self, frame: usize) -> bool {
        let a = self.anim_of(frame);
        let range = self.anim_range(a);
        if frame == range.start {
            return false;
        }
        let rest = range.end - frame;
        let split = Animation {
            name: format!("Animation {}", self.animations.len() + 1),
            len: rest,
            looping: self.animations[a].looping,
        };
        self.animations[a].len -= rest;
        self.animations.insert(a + 1, split);
        true
    }

    /// Joins the section holding `frame` onto the section before it, which keeps its name and loop setting.
    /// Returns false for the first section, which has nothing before it.
    pub fn join_animation(&mut self, frame: usize) -> bool {
        let a = self.anim_of(frame);
        if a == 0 {
            return false;
        }
        let gone = self.animations.remove(a);
        self.animations[a - 1].len += gone.len;
        true
    }
}

/// The animation playing large over the canvas while the Quick preview key is held.
pub struct QuickPreview {
    pub frame: usize,
    /// Milliseconds spent on the frame so far.
    acc: f64,
}

impl App {
    /// Starts Quick preview when its key is held, and stops it when the key is let go. It does not start
    /// while text is being typed, a dialog is open or the start page is showing.
    pub(crate) fn hold_quick_preview(&mut self, held: bool) {
        let allowed = held && self.modal.is_none() && self.text_draft.is_none() && !self.start_page;
        match (allowed, self.quick_preview.is_some()) {
            (true, false) => {
                let start = self.doc.anim_range(self.doc.anim_of(self.frame)).start;
                self.quick_preview = Some(QuickPreview { frame: start, acc: 0.0 });
            }
            (false, true) => self.quick_preview = None,
            _ => {}
        }
    }

    /// Moves Quick preview on by `dt_ms`, looping over the animation the current frame is in, at each frame's
    /// own duration.
    pub(crate) fn advance_quick_preview(&mut self, dt_ms: f64) {
        let range = self.doc.anim_range(self.doc.anim_of(self.frame));
        let Some(q) = self.quick_preview.as_mut() else { return };
        if !range.contains(&q.frame) {
            q.frame = range.start;
        }
        q.acc += dt_ms;
        // Each step is at least a millisecond, so a long pause cannot loop for ever.
        for _ in 0..1000 {
            let d = self.doc.frames[q.frame].duration.max(1) as f64;
            if q.acc < d {
                break;
            }
            q.acc -= d;
            q.frame = if q.frame + 1 < range.end { q.frame + 1 } else { range.start };
        }
    }

    /// The direction the playing tag plays in; forwards when no tag is playing.
    pub(crate) fn play_direction(&self) -> crate::doc::TagDirection {
        self.play_tag.and_then(|i| self.doc.tags.get(i)).map_or(self.play_mode, |t| t.direction)
    }

    /// Advances the Frames playback by `dt_ms`.
    pub(crate) fn advance_playback(&mut self, dt_ms: f64) {
        let dt_ms = dt_ms * self.play_speed as f64 / 100.0;
        let (range, dir) = (self.play_range(), self.play_direction());
        if !self.playing {
            self.play_back = false;
            return;
        }
        let looping = self.doc.loops_at(self.frame);
        if !step(&self.doc, &mut self.frame, &mut self.play_acc, &mut self.play_back, dt_ms, (looping, dir), range) {
            self.playing = false;
        }
    }

    /// Advances the Preview's own playback by `dt_ms`. It has its own frame, so it doesn't move the Frames.
    pub(crate) fn advance_preview(&mut self, dt_ms: f64) {
        let dt_ms = dt_ms * self.play_speed as f64 / 100.0;
        let (range, dir) = (self.play_range(), self.play_direction());
        if !self.preview_playing {
            self.preview_back = false;
            return;
        }
        let looping = self.doc.loops_at(self.preview_frame);
        if !step(
            &self.doc,
            &mut self.preview_frame,
            &mut self.preview_acc,
            &mut self.preview_back,
            dt_ms,
            (looping, dir),
            range,
        ) {
            self.preview_playing = false;
        }
    }
}

impl App {
    /// Starts or stops a preview window's playback. It starts from the frame the source window shows.
    pub(crate) fn toggle_preview_window(&mut self, src: &App) {
        self.preview_playing = !self.preview_playing;
        self.preview_frame = src.frame.min(src.doc.frames.len().saturating_sub(1));
        self.preview_acc = 0.0;
        self.preview_back = false;
    }

    /// Advances a preview window's playback by `dt_ms` through the sprite of `src`. It plays the source's
    /// playing tag, or else the animation section the frame is in, in the source's direction and speed.
    pub(crate) fn advance_preview_window(&mut self, src: &App, dt_ms: f64) {
        if !self.preview_playing {
            self.preview_back = false;
            return;
        }
        let doc = &src.doc;
        self.preview_frame = self.preview_frame.min(doc.frames.len().saturating_sub(1));
        let dt_ms = dt_ms * src.play_speed as f64 / 100.0;
        let dir = src.play_direction();
        let range = match src.play_tag.and_then(|i| doc.tag_range(i)) {
            Some(tag) if tag.contains(&self.preview_frame) => tag,
            _ => doc.frames_of(self.preview_frame),
        };
        let looping = doc.loops_at(self.preview_frame);
        if !step(
            doc,
            &mut self.preview_frame,
            &mut self.preview_acc,
            &mut self.preview_back,
            dt_ms,
            (looping, dir),
            range,
        ) {
            self.preview_playing = false;
        }
    }
}

impl App {
    /// Turns the Loop setting of the animation section the current frame is in on or off. Playback and the
    /// onion skin wrap round the ends of a looping section, and stop at them otherwise.
    pub(crate) fn toggle_loop(&mut self) {
        let a = self.doc.anim_of(self.frame);
        self.push_undo();
        let on = !self.doc.animations[a].looping;
        self.doc.animations[a].looping = on;
        let name = self.doc.animations[a].name.clone();
        self.set_status(if on { format!("{name} loops") } else { format!("{name} plays once") });
    }

    /// Runs one of the animation section commands at the current frame.
    pub(crate) fn run_section(&mut self, cmd: crate::app::Cmd) {
        match cmd {
            crate::app::Cmd::AnimationSplit => {
                let frame = self.frame;
                if self.doc.anim_range(self.doc.anim_of(frame)).start == frame {
                    self.set_status("This frame already starts its animation section");
                    return;
                }
                self.push_undo();
                self.doc.split_animation(frame);
                let name = self.doc.animations[self.doc.anim_of(frame)].name.clone();
                self.set_status(format!("Started {name} at frame {}", frame + 1));
            }
            crate::app::Cmd::AnimationJoin => {
                let a = self.doc.anim_of(self.frame);
                if a == 0 {
                    self.set_status("The first animation section has nothing before it to join");
                    return;
                }
                let name = self.doc.animations[a].name.clone();
                self.push_undo();
                self.doc.join_animation(self.frame);
                self.set_status(format!("Joined {name} to the section before it"));
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Cmd;

    #[test]
    fn the_onion_modes_cycle_and_are_saved_by_name() {
        assert_eq!(OnionMode::default(), OnionMode::Normal);
        assert_eq!(OnionMode::Normal.cycle(), OnionMode::RedBlue);
        assert_eq!(OnionMode::RedBlue.cycle(), OnionMode::Merged);
        assert_eq!(OnionMode::Merged.cycle(), OnionMode::Normal);
        for m in [OnionMode::Normal, OnionMode::RedBlue, OnionMode::Merged] {
            assert_eq!(OnionMode::from_key(m.key()), Some(m));
        }
        assert_eq!(OnionMode::from_key("sideways"), None, "an unknown mode is not guessed");
    }

    /// The frames a playhead visits, one per 100 ms step, for at most `steps` steps.
    fn visited(frame: usize, dir: crate::doc::TagDirection, looping: bool, steps: usize) -> Vec<usize> {
        let mut doc = Sprite::new(1, 1);
        let f = doc.frames[0].clone();
        for i in 0..3 {
            doc.insert_frame_after(i, f.clone());
        }
        let (mut frame, mut acc, mut back, mut out) = (frame, 0.0, false, Vec::new());
        for _ in 0..steps {
            if !step(&doc, &mut frame, &mut acc, &mut back, 100.0, (looping, dir), 0..4) {
                break;
            }
            out.push(frame);
        }
        out
    }

    #[test]
    fn tags_play_forwards_backwards_and_ping_pong() {
        use crate::doc::TagDirection::*;
        assert_eq!(visited(0, Forward, true, 5), vec![1, 2, 3, 0, 1]);
        assert_eq!(visited(0, Reverse, true, 5), vec![3, 2, 1, 0, 3]);
        assert_eq!(visited(0, PingPong, true, 7), vec![1, 2, 3, 2, 1, 0, 1]);
        assert_eq!(visited(0, Forward, false, 9), vec![1, 2, 3], "stops at the end when not looping");
        assert_eq!(visited(0, PingPong, false, 9), vec![1, 2, 3, 2, 1, 0], "one pass there and back");
    }

    #[test]
    fn a_playhead_outside_its_tag_starts_again_inside_it() {
        use crate::doc::TagDirection::*;
        // The tag now covers frames 1 to 2 only; a playhead on frame 0 jumps in.
        let mut doc = Sprite::new(1, 1);
        let f = doc.frames[0].clone();
        for i in 0..2 {
            doc.insert_frame_after(i, f.clone());
        }
        let (mut frame, mut acc, mut back) = (0usize, 0.0, false);
        assert!(step(&doc, &mut frame, &mut acc, &mut back, 100.0, (true, PingPong), 1..3));
        assert_eq!(frame, 1, "the first frame of the tag");
    }

    #[test]
    fn playback_stays_inside_the_current_animation() {
        let mut app = App::new();
        app.run(Cmd::FrameNew);
        app.doc.add_animation(100);
        app.frame = 2;
        app.run(Cmd::FrameNew);
        app.frame = app.doc.anim_range(1).start;
        assert_eq!(app.frame, 2);
        app.doc.animations[1].looping = true;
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
        app.doc.animations[0].looping = true;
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
    fn an_animation_section_can_be_split_and_joined() {
        let mut app = App::new();
        app.run(Cmd::FrameNew);
        app.run(Cmd::FrameNew);
        app.frame = 1;
        app.run(Cmd::AnimationSplit);
        assert_eq!(app.doc.animations.iter().map(|a| a.len).collect::<Vec<_>>(), vec![1, 2]);
        assert_eq!(app.doc.anim_of(2), 1, "frame 3 is in the new section");
        app.run(Cmd::AnimationSplit);
        assert_eq!(app.doc.animations.len(), 2, "a frame that already starts a section splits nothing");
        app.frame = 2;
        app.run(Cmd::AnimationJoin);
        assert_eq!(app.doc.animations.iter().map(|a| a.len).collect::<Vec<_>>(), vec![3]);
        app.run(Cmd::AnimationJoin);
        assert_eq!(app.doc.animations.len(), 1, "the first section has nothing to join to");
    }

    #[test]
    fn each_animation_section_loops_on_its_own() {
        let mut app = App::new();
        for _ in 0..3 {
            app.run(Cmd::FrameNew);
        }
        app.frame = 2;
        app.run(Cmd::AnimationSplit);
        assert_eq!(app.doc.animations.iter().map(|a| a.len).collect::<Vec<_>>(), vec![2, 2]);
        app.doc.animations[0].looping = false;
        app.doc.animations[1].looping = true;
        // The first section plays once: it stops on its last frame.
        app.frame = 0;
        app.run(Cmd::PlayToggle);
        app.tick(150.0);
        assert_eq!(app.frame, 1);
        app.tick(150.0);
        assert!(!app.playing, "the first section stops at its end");
        // The second section loops over its own two frames.
        app.frame = 2;
        app.run(Cmd::PlayToggle);
        for _ in 0..4 {
            app.tick(150.0);
            assert!((2..4).contains(&app.frame), "it loops inside the second section: {}", app.frame);
        }
        assert!(app.playing);
    }

    #[test]
    fn the_loop_setting_is_the_current_sections() {
        let mut app = App::new();
        app.run(Cmd::FrameNew);
        app.run(Cmd::FrameNew);
        app.frame = 1;
        app.run(Cmd::AnimationSplit);
        app.frame = 2;
        assert!(app.doc.loops_at(2));
        app.run(Cmd::LoopToggle);
        assert!(!app.doc.loops_at(2), "the second section stops looping");
        assert!(app.doc.loops_at(0), "the first is left alone");
        app.run(Cmd::Undo);
        assert!(app.doc.loops_at(2), "undo puts it back");
    }

    #[test]
    fn a_preview_window_plays_the_source_sprite_at_its_speed() {
        let mut src = App::new();
        src.run(Cmd::FrameNew);
        src.run(Cmd::FrameNew);
        src.frame = 0;
        let mut own = App::new();
        own.toggle_preview_window(&src);
        assert!(own.preview_playing);
        assert_eq!(own.preview_frame, 0, "it starts from the frame the source shows");
        own.advance_preview_window(&src, 150.0);
        assert_eq!(own.preview_frame, 1);
        src.play_speed = 200;
        own.preview_frame = 0;
        own.preview_acc = 0.0;
        own.advance_preview_window(&src, 60.0);
        assert_eq!(own.preview_frame, 1, "at 200% speed, 60 ms is 120 ms of frames");
    }

    #[test]
    fn a_preview_window_stops_at_the_end_of_a_section_that_does_not_loop() {
        let mut src = App::new();
        src.run(Cmd::FrameNew);
        src.doc.animations[0].looping = false;
        let mut own = App::new();
        own.toggle_preview_window(&src);
        own.advance_preview_window(&src, 150.0);
        own.advance_preview_window(&src, 150.0);
        assert!(!own.preview_playing, "it plays once and stops on the last frame");
        assert_eq!(own.preview_frame, 1);
    }

    #[test]
    fn a_preview_window_plays_the_source_tag_when_one_is_playing() {
        let mut src = App::new();
        for _ in 0..3 {
            src.run(Cmd::FrameNew);
        }
        src.run(Cmd::TagAdd);
        src.frame = 2;
        src.frame_anchor = 2;
        src.doc.tags[0].from = 2;
        src.doc.tags[0].to = 3;
        src.play_tag = Some(0);
        let mut own = App::new();
        own.preview_frame = 2;
        own.preview_playing = true;
        for _ in 0..3 {
            own.advance_preview_window(&src, 150.0);
            assert!((2..4).contains(&own.preview_frame), "it stays in the tag: {}", own.preview_frame);
        }
    }

    #[test]
    fn playback_advances_and_stops() {
        let mut app = App::new();
        app.run(Cmd::FrameNew);
        app.run(Cmd::FrameFirst);
        app.doc.animations[0].looping = false;
        app.run(Cmd::PlayToggle);
        app.tick(150.0);
        assert_eq!(app.frame, 1);
        app.tick(150.0);
        assert!(!app.playing);
    }
}
